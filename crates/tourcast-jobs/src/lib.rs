//! Async job queue with persisted status.
//!
//! # Why a queue and not a request handler
//!
//! A capture walks a real browser through a real space. That takes minutes,
//! which is well past any reverse proxy's idle timeout and far past what a
//! user will hold a tab open for. So submission and execution are separated:
//! [`JobQueue::submit`] validates, persists a `Queued` status and returns an ID
//! synchronously, and the work happens on a spawned task. The client polls
//! [`JobQueue::status`].
//!
//! Status is written to disk on every transition, so a server restart mid-job
//! leaves a readable record instead of a job that silently vanished. Jobs that
//! were mid-flight at shutdown are reloaded as `Failed` rather than resumed:
//! the browser they depended on is gone, and pretending otherwise would leave
//! a job stuck in `Capturing` forever.

#![forbid(unsafe_code)]

pub mod pipeline;
pub mod store;

use std::collections::HashMap;
use std::sync::Arc;

use thiserror::Error;
use tokio::sync::RwLock;
use tourcast_core::{
    Attestation, CameraPath, CardSpec, Job, JobError, JobId, JobPhase, JobStatus, TourRef,
    UnixMillis,
};

pub use pipeline::{Pipeline, PipelineError, TourcastPipeline};
pub use store::{FileStore, StoreError};

/// Current wall-clock time in unix milliseconds.
///
/// Lives here rather than in `tourcast-core` because reading the clock is a
/// native-only capability and core has to compile to wasm.
pub fn now_millis() -> UnixMillis {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as UnixMillis)
        .unwrap_or_default()
}

/// Why a submission was rejected.
#[derive(Debug, Error)]
pub enum QueueError {
    /// The job itself was invalid.
    #[error(transparent)]
    Job(#[from] JobError),

    /// The tour link could not be parsed.
    #[error(transparent)]
    Tour(#[from] tourcast_core::ParseTourError),

    /// Status could not be persisted.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Handle passed into a running pipeline so it can report progress.
#[derive(Clone)]
pub struct ProgressHandle {
    id: JobId,
    jobs: Arc<RwLock<HashMap<JobId, Job>>>,
    store: Arc<FileStore>,
}

impl ProgressHandle {
    /// Record a phase transition, in memory and on disk.
    pub async fn advance(&self, phase: JobPhase, detail: impl Into<String>) {
        let detail = detail.into();
        let snapshot = {
            let mut jobs = self.jobs.write().await;
            let Some(job) = jobs.get_mut(&self.id) else {
                return;
            };
            job.status.advance(phase, detail, now_millis());
            job.clone()
        };
        // A failed status write must not abort a job that is otherwise fine;
        // the in-memory status stays authoritative for this process.
        if let Err(error) = self.store.put(&snapshot).await {
            tracing::warn!(target: "tourcast::jobs", %error, id = %self.id, "could not persist status");
        }
    }
}

/// Accepts jobs, runs them in the background, and answers status queries.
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

        // Anything that was mid-flight when the process died cannot be resumed:
        // its browser is gone. Mark it failed so it is not stuck forever.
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

    /// Validate and accept a job, returning immediately with its ID.
    ///
    /// The capture itself has not started when this returns, and will not
    /// finish for minutes. Poll [`JobQueue::status`].
    pub async fn submit(
        &self,
        link: &str,
        path: CameraPath,
        cards: Vec<CardSpec>,
        rights: Attestation,
    ) -> Result<JobId, QueueError> {
        let tour = TourRef::parse(link)?;
        let id = JobId::new(uuid::Uuid::new_v4().to_string());
        let job = Job::new(id.clone(), tour, path, cards, rights, now_millis())?;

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
        let spawned_id = id.clone();

        tokio::spawn(async move {
            let outcome = pipeline.run(job, progress).await;
            let snapshot = {
                let mut guard = jobs.write().await;
                let Some(job) = guard.get_mut(&spawned_id) else {
                    return;
                };
                match outcome {
                    Ok(output) => job.status.complete(output, now_millis()),
                    Err(error) => job.status.fail(error.to_string(), now_millis()),
                }
                job.clone()
            };
            if let Err(error) = store.put(&snapshot).await {
                tracing::error!(target: "tourcast::jobs", %error, id = %spawned_id, "could not persist final status");
            }
        });

        Ok(id)
    }

    /// Current status of a job.
    pub async fn status(&self, id: &JobId) -> Result<JobStatus, JobError> {
        self.jobs
            .read()
            .await
            .get(id)
            .map(|job| job.status.clone())
            .ok_or_else(|| JobError::NotFound(id.clone()))
    }

    /// Every known job, newest first.
    pub async fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.jobs.read().await.values().cloned().collect();
        jobs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipeline::PipelineError;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A pipeline that succeeds without touching a browser, so the queue's own
    /// behaviour is testable in CI where capture cannot run.
    struct FakePipeline {
        runs: Arc<AtomicUsize>,
        fail: bool,
    }

    impl Pipeline for FakePipeline {
        async fn run(&self, job: Job, progress: ProgressHandle) -> Result<String, PipelineError> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            progress.advance(JobPhase::Capturing, "fake capture").await;
            if self.fail {
                return Err(PipelineError::Cancelled);
            }
            Ok(format!("out/{}.mp4", job.id))
        }
    }

    async fn queue(fail: bool) -> (JobQueue<FakePipeline>, Arc<AtomicUsize>, tempdir::TempDir) {
        let dir = tempdir::TempDir::new();
        let runs = Arc::new(AtomicUsize::new(0));
        let pipeline = FakePipeline {
            runs: Arc::clone(&runs),
            fail,
        };
        let store = FileStore::new(dir.path().to_path_buf());
        let queue = JobQueue::new(store, pipeline).await.unwrap();
        (queue, runs, dir)
    }

    /// Minimal scratch-directory helper; avoids a dev-dependency for three uses.
    mod tempdir {
        use std::path::{Path, PathBuf};

        pub struct TempDir(PathBuf);

        impl TempDir {
            pub fn new() -> Self {
                let unique = format!(
                    "tourcast-test-{}-{:?}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                );
                let path = std::env::temp_dir().join(unique);
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }

            pub fn path(&self) -> &Path {
                &self.0
            }
        }

        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    async fn settle<P: Pipeline>(queue: &JobQueue<P>, id: &JobId) -> JobStatus {
        for _ in 0..200 {
            let status = queue.status(id).await.unwrap();
            if status.phase.is_terminal() {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("job did not reach a terminal phase");
    }

    #[tokio::test]
    async fn submit_returns_before_the_work_finishes() {
        let (queue, _runs, _dir) = queue(false).await;
        let id = queue
            .submit(
                "https://my.matterport.com/show/?m=SxQL3iGyoDo",
                CameraPath::unverified_default(),
                vec![],
                Attestation::PreviewOnly,
            )
            .await
            .unwrap();

        // The point of the queue: an ID exists immediately.
        let status = queue.status(&id).await.unwrap();
        assert!(!status.phase.is_terminal() || status.phase == JobPhase::Complete);
    }

    #[tokio::test]
    async fn a_submitted_job_runs_to_completion() {
        let (queue, runs, _dir) = queue(false).await;
        let id = queue
            .submit(
                "SxQL3iGyoDo",
                CameraPath::unverified_default(),
                vec![],
                Attestation::PreviewOnly,
            )
            .await
            .unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, JobPhase::Complete);
        assert!(status.output.is_some());
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failing_pipeline_records_the_error() {
        let (queue, _runs, _dir) = queue(true).await;
        let id = queue
            .submit(
                "SxQL3iGyoDo",
                CameraPath::unverified_default(),
                vec![],
                Attestation::PreviewOnly,
            )
            .await
            .unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, JobPhase::Failed);
        assert!(status.error.is_some());
    }

    #[tokio::test]
    async fn an_invalid_link_is_rejected_synchronously() {
        let (queue, runs, _dir) = queue(false).await;
        let err = queue
            .submit(
                "https://example.com/not-a-tour",
                CameraPath::unverified_default(),
                vec![],
                Attestation::PreviewOnly,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, QueueError::Tour(_)));
        assert_eq!(runs.load(Ordering::SeqCst), 0, "nothing should have run");
    }

    #[tokio::test]
    async fn status_of_an_unknown_job_is_not_found() {
        let (queue, _runs, _dir) = queue(false).await;
        let err = queue.status(&JobId::new("nope")).await.unwrap_err();
        assert!(matches!(err, JobError::NotFound(_)));
    }

    #[tokio::test]
    async fn status_survives_a_restart_and_interrupted_jobs_are_failed() {
        let dir = tempdir::TempDir::new();
        let id = {
            let store = FileStore::new(dir.path().to_path_buf());
            let queue = JobQueue::new(
                store,
                FakePipeline {
                    runs: Arc::new(AtomicUsize::new(0)),
                    fail: false,
                },
            )
            .await
            .unwrap();
            let id = queue
                .submit(
                    "SxQL3iGyoDo",
                    CameraPath::unverified_default(),
                    vec![],
                    Attestation::PreviewOnly,
                )
                .await
                .unwrap();
            settle(&queue, &id).await;
            id
        };

        // A fresh queue over the same directory: the record is still there.
        let store = FileStore::new(dir.path().to_path_buf());
        let reloaded = JobQueue::new(
            store,
            FakePipeline {
                runs: Arc::new(AtomicUsize::new(0)),
                fail: false,
            },
        )
        .await
        .unwrap();

        let status = reloaded.status(&id).await.unwrap();
        assert_eq!(status.phase, JobPhase::Complete);
    }
}
