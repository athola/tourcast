//! Async job queue with persisted status.
//!
//! # Why a queue and not a request handler
//!
//! A capture drives a real browser through real geometry: minutes of
//! wall-clock, far past any reverse proxy's idle timeout and well past what
//! anyone will hold a tab open for. So submission and execution are separated.
//! [`JobQueue::submit`] validates, persists a `Queued` record and returns an id
//! synchronously; the work happens on a spawned task; the client polls
//! [`JobQueue::status`].
//!
//! Status is written to disk on every transition, so a restart mid-job leaves a
//! readable record rather than a job that silently vanished. Jobs that were
//! in-flight at shutdown reload as `Failed` rather than resumed: the browser
//! they depended on is gone, and leaving one stuck in `Capturing` forever is
//! worse than admitting it died.

pub mod pipeline;
pub mod status;
pub mod store;

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::RwLock;
use tourcast_core::{parse_link, Aspect, Attestation, IngestError, Listing};

pub use pipeline::{Pipeline, PipelineError, TourcastPipeline};
pub use status::{now_millis, JobIdExt};
pub use store::{FileStore, StoreError};
pub use tourcast_core::{Job, JobId, JobStatus, Phase, UnixMillis};

/// Why a submission was rejected.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    /// The link could not be read as a Matterport reference.
    #[error(transparent)]
    Ingest(#[from] IngestError),

    /// Status could not be persisted.
    #[error(transparent)]
    Store(#[from] StoreError),

    /// No job with the given id exists.
    #[error("no job with id `{0}`")]
    NotFound(JobId),
}

/// Handle passed into a running pipeline so it can report progress.
#[derive(Clone)]
pub struct ProgressHandle {
    id: JobId,
    jobs: Arc<RwLock<HashMap<JobId, Job>>>,
    store: Arc<FileStore>,
}

impl ProgressHandle {
    /// Record a stage transition: to disk first, then in memory.
    ///
    /// That order matters. A caller that can see a status must be able to
    /// assume it is durable, so the write happens before the value becomes
    /// observable. Publishing first would let a reader act on a status that a
    /// crash could still erase.
    pub async fn advance(&self, phase: Phase, detail: impl Into<String>) {
        let detail = detail.into();
        let updated = {
            let jobs = self.jobs.read().await;
            let Some(job) = jobs.get(&self.id) else {
                return;
            };
            let mut job = job.clone();
            job.status.advance(phase, detail, now_millis());
            job
        };

        // A failed write must not abort a job that is otherwise fine, so the
        // in-memory status is still published; it just is not durable.
        if let Err(error) = self.store.put(&updated).await {
            tracing::warn!(id = %self.id, %error, "could not persist status");
        }
        self.jobs.write().await.insert(self.id.clone(), updated);
    }
}

/// Accepts jobs, runs them in the background, answers status queries.
pub struct JobQueue<P: Pipeline> {
    jobs: Arc<RwLock<HashMap<JobId, Job>>>,
    store: Arc<FileStore>,
    pipeline: Arc<P>,
}

impl<P: Pipeline> Clone for JobQueue<P> {
    fn clone(&self) -> Self {
        Self {
            jobs: Arc::clone(&self.jobs),
            store: Arc::clone(&self.store),
            pipeline: Arc::clone(&self.pipeline),
        }
    }
}

impl<P: Pipeline> JobQueue<P> {
    /// Build a queue over the given store, reloading any persisted jobs.
    pub async fn new(store: FileStore, pipeline: P) -> Result<Self, StoreError> {
        let mut jobs = store.load_all().await?;

        // Anything in-flight when the process died cannot be resumed: its
        // browser is gone. Mark it failed so it is not stuck forever.
        for job in jobs.values_mut() {
            if !job.status.phase.is_terminal() {
                job.status
                    .fail("interrupted by a server restart", now_millis());
            }
        }

        let store = Arc::new(store);
        for job in jobs.values() {
            store.put(job).await?;
        }

        Ok(Self {
            jobs: Arc::new(RwLock::new(jobs)),
            store,
            pipeline: Arc::new(pipeline),
        })
    }

    /// Validate and accept a job, returning immediately with its id.
    ///
    /// The capture has not started when this returns and will not finish for
    /// minutes. Poll [`JobQueue::status`].
    pub async fn submit(
        &self,
        link: &str,
        aspect: Aspect,
        listing: Option<Listing>,
        rights: Attestation,
    ) -> Result<JobId, QueueError> {
        let model = parse_link(link)?;
        let id = JobId::generate();
        let job = Job::new(id.clone(), model, aspect, listing, rights, now_millis());

        // Persist before spawning: if the process dies in between, the job is
        // recoverable as an interrupted record rather than lost entirely.
        self.store.put(&job).await?;
        self.jobs.write().await.insert(id.clone(), job.clone());

        let progress = ProgressHandle {
            id: id.clone(),
            jobs: Arc::clone(&self.jobs),
            store: Arc::clone(&self.store),
        };
        let pipeline = Arc::clone(&self.pipeline);
        let jobs = Arc::clone(&self.jobs);
        let store = Arc::clone(&self.store);
        let spawned = id.clone();

        tokio::spawn(async move {
            let outcome = pipeline.run(job, progress).await;

            // Persist before publishing, as in `ProgressHandle::advance`: a
            // terminal status a caller can see must already be on disk.
            let updated = {
                let guard = jobs.read().await;
                let Some(job) = guard.get(&spawned) else {
                    return;
                };
                let mut job = job.clone();
                match outcome {
                    Ok(output) => job.status.complete(output, now_millis()),
                    Err(error) => job.status.fail(error.to_string(), now_millis()),
                }
                job
            };

            if let Err(error) = store.put(&updated).await {
                tracing::error!(id = %spawned, %error, "could not persist final status");
            }
            jobs.write().await.insert(spawned.clone(), updated);
        });

        Ok(id)
    }

    /// Current status of a job.
    pub async fn status(&self, id: &JobId) -> Result<JobStatus, QueueError> {
        self.jobs
            .read()
            .await
            .get(id)
            .map(|job| job.status.clone())
            .ok_or_else(|| QueueError::NotFound(id.clone()))
    }

    /// Every known job, newest first.
    pub async fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.jobs.read().await.values().cloned().collect();
        jobs.sort_by_key(|job| std::cmp::Reverse(job.created_at));
        jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A pipeline that never touches a browser, so the queue's own behaviour
    /// is testable in CI where capture cannot run.
    struct FakePipeline {
        runs: Arc<AtomicUsize>,
        fail: bool,
    }

    impl Pipeline for FakePipeline {
        async fn run(
            &self,
            job: Job,
            progress: ProgressHandle,
        ) -> Result<Utf8PathBuf, PipelineError> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            progress.advance(Phase::Capturing, "fake capture").await;
            if self.fail {
                return Err(PipelineError::Cancelled);
            }
            Ok(Utf8PathBuf::from(format!("out/{}.mp4", job.id)))
        }
    }

    /// Minimal scratch directory; avoids a dev-dependency for a few uses.
    struct TempDir(Utf8PathBuf);

    impl TempDir {
        fn new() -> Self {
            // Tests run in parallel in one process, so the pid and the
            // millisecond clock are not enough to keep names apart: two tests
            // starting in the same millisecond shared a directory and deleted
            // each other's records on drop.
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let unique = format!(
                "tourcast-jobs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            );
            let path = Utf8PathBuf::from_path_buf(std::env::temp_dir())
                .unwrap()
                .join(unique);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn pipeline(runs: &Arc<AtomicUsize>, fail: bool) -> FakePipeline {
        FakePipeline {
            runs: Arc::clone(runs),
            fail,
        }
    }

    async fn settle<P: Pipeline>(queue: &JobQueue<P>, id: &JobId) -> JobStatus {
        for _ in 0..300 {
            let status = queue.status(id).await.unwrap();
            if status.phase.is_terminal() {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("job never reached a terminal phase");
    }

    #[tokio::test]
    async fn a_submitted_job_runs_to_completion() {
        let dir = TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
            .await
            .unwrap();

        let id = queue
            .submit(
                "https://my.matterport.com/show/?m=TpHDzFKGCGi",
                Aspect::Vertical,
                None,
                Attestation::PreviewOnly,
            )
            .await
            .unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, Phase::Complete);
        assert!(status.output.is_some());
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failing_pipeline_records_the_error() {
        let dir = TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, true))
            .await
            .unwrap();

        let id = queue
            .submit(
                "TpHDzFKGCGi",
                Aspect::Square,
                None,
                Attestation::PreviewOnly,
            )
            .await
            .unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, Phase::Failed);
        assert!(status.error.is_some());
    }

    #[tokio::test]
    async fn an_invalid_link_is_rejected_synchronously_and_runs_nothing() {
        let dir = TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
            .await
            .unwrap();

        let err = queue
            .submit(
                "https://example.com/not-a-tour",
                Aspect::Landscape,
                None,
                Attestation::PreviewOnly,
            )
            .await
            .unwrap_err();

        assert!(matches!(err, QueueError::Ingest(_)));
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn status_of_an_unknown_job_is_not_found() {
        let dir = TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
            .await
            .unwrap();

        let err = queue.status(&JobId::new("nope")).await.unwrap_err();
        assert!(matches!(err, QueueError::NotFound(_)));
    }

    #[tokio::test]
    async fn status_survives_a_restart() {
        let dir = TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));

        let id = {
            let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
                .await
                .unwrap();
            let id = queue
                .submit(
                    "TpHDzFKGCGi",
                    Aspect::Vertical,
                    None,
                    Attestation::PreviewOnly,
                )
                .await
                .unwrap();
            settle(&queue, &id).await;
            id
        };

        // A fresh queue over the same directory still knows about the job.
        let reloaded = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
            .await
            .unwrap();
        assert_eq!(reloaded.status(&id).await.unwrap().phase, Phase::Complete);
    }

    #[tokio::test]
    async fn a_job_interrupted_by_a_restart_is_failed_not_left_running() {
        let dir = TempDir::new();

        // Hand-write a record stuck mid-capture, as a crash would leave it.
        let store = FileStore::new(dir.0.clone());
        let mut job = Job::new(
            JobId::generate(),
            tourcast_core::ModelId::new("TpHDzFKGCGi").unwrap(),
            Aspect::Vertical,
            None,
            Attestation::PreviewOnly,
            0,
        );
        job.status.advance(Phase::Capturing, "mid-flight", 1);
        store.put(&job).await.unwrap();

        let runs = Arc::new(AtomicUsize::new(0));
        let queue = JobQueue::new(FileStore::new(dir.0.clone()), pipeline(&runs, false))
            .await
            .unwrap();

        let status = queue.status(&job.id).await.unwrap();
        assert_eq!(status.phase, Phase::Failed);
        assert_eq!(
            runs.load(Ordering::SeqCst),
            0,
            "it must not be silently re-run"
        );
    }
}
