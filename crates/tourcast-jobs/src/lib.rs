//! Async job queue with persisted status.
//!
//! A capture takes minutes, far past any request timeout. So
//! [`JobQueue::submit`] persists a queued record and returns an id, the work
//! runs on a spawned task, and the client polls [`JobQueue::job`].

mod pipeline;
mod store;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::RwLock;
use tourcast_core::{
    Aspect, Attestation, IngestError, Job, JobId, JobStatus, Listing, Phase, UnixMillis, parse_link,
};

pub use pipeline::{Pipeline, PipelineError, TourcastPipeline};
pub use store::{FileStore, StoreError};

#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error(transparent)]
    Ingest(#[from] IngestError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("no job with id `{0}`")]
    NotFound(JobId),
}

fn now_millis() -> UnixMillis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as UnixMillis)
        .unwrap_or_default()
}

/// The job table and the disk behind it.
struct Jobs {
    table: RwLock<HashMap<JobId, Job>>,
    store: FileStore,
}

impl Jobs {
    /// Change a job's status: on disk first, then in memory, so a status a
    /// caller can see is one a crash cannot erase.
    async fn update(&self, id: &JobId, change: impl FnOnce(&mut JobStatus)) {
        let Some(mut job) = self.table.read().await.get(id).cloned() else {
            return;
        };
        change(&mut job.status);

        // A failed write must not abort a job that is otherwise fine.
        if let Err(error) = self.store.put(&job).await {
            tracing::warn!(%id, %error, "could not persist status");
        }
        self.table.write().await.insert(id.clone(), job);
    }
}

/// Passed into a running pipeline so it can report progress.
pub struct ProgressHandle {
    id: JobId,
    jobs: Arc<Jobs>,
}

impl ProgressHandle {
    pub async fn advance(&self, phase: Phase) {
        self.jobs
            .update(&self.id, |status| status.advance(phase, now_millis()))
            .await;
    }
}

/// Accepts jobs, runs them in the background, answers for their progress.
pub struct JobQueue<P: Pipeline> {
    jobs: Arc<Jobs>,
    pipeline: Arc<P>,
}

impl<P: Pipeline> JobQueue<P> {
    /// Build a queue over the given store, reloading any persisted jobs.
    ///
    /// Jobs in flight when the process died are failed, not resumed: their
    /// browser is gone.
    pub async fn new(store: FileStore, pipeline: P) -> Result<Self, StoreError> {
        let mut table = store.load_all().await?;
        for job in table.values_mut() {
            if !job.status.phase.is_terminal() {
                job.status
                    .fail("interrupted by a server restart", now_millis());
                store.put(job).await?;
            }
        }

        Ok(Self {
            jobs: Arc::new(Jobs {
                table: RwLock::new(table),
                store,
            }),
            pipeline: Arc::new(pipeline),
        })
    }

    /// Validate and accept a job, returning its id before any work starts.
    pub async fn submit(
        &self,
        link: &str,
        aspect: Aspect,
        listing: Option<Listing>,
        rights: Attestation,
    ) -> Result<JobId, QueueError> {
        let model = parse_link(link)?;
        let id = JobId::new(uuid::Uuid::new_v4().to_string());
        let job = Job::new(id.clone(), model, aspect, listing, rights, now_millis());

        self.jobs.store.put(&job).await?;
        self.jobs
            .table
            .write()
            .await
            .insert(id.clone(), job.clone());

        let progress = ProgressHandle {
            id: id.clone(),
            jobs: Arc::clone(&self.jobs),
        };
        let pipeline = Arc::clone(&self.pipeline);
        tokio::spawn(async move {
            let outcome = pipeline.run(job, &progress).await;
            progress
                .jobs
                .update(&progress.id, |status| match outcome {
                    Ok(output) => status.complete(output, now_millis()),
                    Err(error) => status.fail(error.to_string(), now_millis()),
                })
                .await;
        });

        Ok(id)
    }

    /// A job as it stands now.
    pub async fn job(&self, id: &JobId) -> Result<Job, QueueError> {
        self.jobs
            .table
            .read()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| QueueError::NotFound(id.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Stands in for the real pipeline, which needs a display.
    #[derive(Default)]
    struct FakePipeline {
        runs: Arc<AtomicUsize>,
        fail: bool,
    }

    impl Pipeline for FakePipeline {
        async fn run(
            &self,
            job: Job,
            progress: &ProgressHandle,
        ) -> Result<Utf8PathBuf, PipelineError> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            progress.advance(Phase::Capturing).await;
            if self.fail {
                return Err(std::io::Error::other("fake failure").into());
            }
            Ok(format!("out/{}.mp4", job.id).into())
        }
    }

    struct TempDir(Utf8PathBuf);

    impl TempDir {
        fn new() -> Self {
            // Tests share a process, so the pid alone does not separate them.
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = Utf8PathBuf::from_path_buf(std::env::temp_dir())
                .unwrap()
                .join(format!(
                    "tourcast-jobs-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::SeqCst)
                ));
            Self(path)
        }

        async fn queue(&self, pipeline: FakePipeline) -> JobQueue<FakePipeline> {
            JobQueue::new(FileStore::new(&self.0), pipeline)
                .await
                .unwrap()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn submit(queue: &JobQueue<FakePipeline>, link: &str) -> Result<JobId, QueueError> {
        queue
            .submit(link, Aspect::Vertical, None, Attestation::PreviewOnly)
            .await
    }

    async fn settle(queue: &JobQueue<FakePipeline>, id: &JobId) -> JobStatus {
        for _ in 0..300 {
            let status = queue.job(id).await.unwrap().status;
            if status.phase.is_terminal() {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("job never reached a terminal phase");
    }

    #[tokio::test]
    async fn a_job_runs_to_completion_and_survives_a_restart() {
        let dir = TempDir::new();
        let queue = dir.queue(FakePipeline::default()).await;
        let id = submit(&queue, "TpHDzFKGCGi").await.unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, Phase::Complete);
        assert_eq!(status.output, Some(format!("out/{id}.mp4").into()));

        let reloaded = dir.queue(FakePipeline::default()).await;
        assert_eq!(reloaded.job(&id).await.unwrap().status, status);
    }

    #[tokio::test]
    async fn a_failing_pipeline_records_the_error() {
        let dir = TempDir::new();
        let queue = dir
            .queue(FakePipeline {
                fail: true,
                ..Default::default()
            })
            .await;
        let id = submit(&queue, "TpHDzFKGCGi").await.unwrap();

        let status = settle(&queue, &id).await;
        assert_eq!(status.phase, Phase::Failed);
        assert!(status.error.unwrap().contains("fake failure"));
    }

    #[tokio::test]
    async fn an_invalid_link_is_rejected_and_runs_nothing() {
        let dir = TempDir::new();
        let pipeline = FakePipeline::default();
        let runs = Arc::clone(&pipeline.runs);
        let queue = dir.queue(pipeline).await;

        let result = submit(&queue, "https://example.com/not-a-tour").await;
        assert!(matches!(result, Err(QueueError::Ingest(_))));
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_job_interrupted_by_a_restart_is_failed_not_rerun() {
        let dir = TempDir::new();
        let mut job = Job::new(
            JobId::new("interrupted"),
            tourcast_core::ModelId::new("TpHDzFKGCGi").unwrap(),
            Aspect::Vertical,
            None,
            Attestation::PreviewOnly,
            0,
        );
        job.status.advance(Phase::Capturing, 1);
        FileStore::new(&dir.0).put(&job).await.unwrap();

        let pipeline = FakePipeline::default();
        let runs = Arc::clone(&pipeline.runs);
        let queue = dir.queue(pipeline).await;

        assert_eq!(
            queue.job(&job.id).await.unwrap().status.phase,
            Phase::Failed
        );
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }
}
