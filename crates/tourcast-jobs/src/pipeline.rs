//! The capture → render → assemble pipeline.

use camino::{Utf8Path, Utf8PathBuf};
use tourcast_capture::{CaptureError, default_walkthrough};
use tourcast_core::ShowcaseOptions;
use tourcast_render::RenderError;
use tourcast_video::{AssembleRequest, VideoError};

use crate::ProgressHandle;
use tourcast_core::{Job, Phase};

/// Why a pipeline run failed.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    /// The walkthrough capture failed.
    #[error(transparent)]
    Capture(#[from] CaptureError),

    /// The card failed to render.
    #[error(transparent)]
    Render(#[from] RenderError),

    /// Assembly failed.
    #[error(transparent)]
    Video(#[from] VideoError),

    /// Creating a working directory failed.
    #[error("i/o error running the pipeline: {0}")]
    Io(#[from] std::io::Error),

    /// The run was abandoned.
    #[error("job was cancelled")]
    Cancelled,
}

/// Runs a job end to end.
///
/// A trait so the queue can be tested without a browser. Capture needs a real
/// display and therefore cannot run in CI, but the queue's own semantics — that
/// submit returns immediately, that status is persisted, that a failure is
/// recorded rather than lost — can and should be tested there.
pub trait Pipeline: Send + Sync + 'static {
    /// Run `job`, reporting progress, and return the output path on success.
    fn run(
        &self,
        job: Job,
        progress: ProgressHandle,
    ) -> impl std::future::Future<Output = Result<Utf8PathBuf, PipelineError>> + Send;
}

/// The real pipeline: headed capture, Typst card, ffmpeg assembly.
#[derive(Debug, Clone)]
pub struct TourcastPipeline {
    work_dir: Utf8PathBuf,
}

impl TourcastPipeline {
    /// Run jobs under `work_dir`, one subdirectory per job.
    pub fn new(work_dir: impl Into<Utf8PathBuf>) -> Self {
        Self {
            work_dir: work_dir.into(),
        }
    }
}

impl Pipeline for TourcastPipeline {
    async fn run(&self, job: Job, progress: ProgressHandle) -> Result<Utf8PathBuf, PipelineError> {
        let job_dir: Utf8PathBuf = self.work_dir.join(job.id.as_str());
        tokio::fs::create_dir_all(&job_dir).await?;

        progress
            .advance(Phase::Capturing, "Starting the browser")
            .await;
        let footage = tourcast_capture::capture(
            &job.model,
            &ShowcaseOptions::default(),
            job.aspect,
            default_walkthrough(),
            &job_dir.join("capture"),
        )
        .await?;

        // Without listing facts there is no card to render and nothing to
        // assemble onto the footage, so the footage is the deliverable.
        // Inventing listing details would be worse than returning less.
        let Some(listing) = job.listing.as_ref() else {
            return Ok(footage.video_path);
        };

        progress
            .advance(Phase::RenderingCard, "Rendering end card")
            .await;
        let end_card = tourcast_render::render(
            tourcast_render::Card::End,
            listing,
            job.aspect,
            &job_dir.join("endcard.png"),
        )
        .await?;

        progress.advance(Phase::Assembling, "Assembling cut").await;
        let out: Utf8PathBuf = job_dir.join("cut.mp4");
        let assembled = tourcast_video::assemble(
            &AssembleRequest {
                footage: footage.video_path,
                end_card,
                end_card_seconds: 6.0,
                voiceover: None,
                captions: None,
                aspect: job.aspect,
                // Measured by the sidecar rather than guessed: everything
                // before the first beat is page load and warmup.
                trim_head_seconds: footage.beats_started_at_seconds,
                // Driven by the job's rights basis, not by an operator
                // preference: an unlicensed cut must not leave the pipeline
                // looking publishable.
                watermark: job.rights.requires_watermark(),
            },
            &out,
        )
        .await?;

        Ok(assembled)
    }
}

/// Working directory for a given job.
pub fn job_dir(work_dir: &Utf8Path, id: &tourcast_core::JobId) -> Utf8PathBuf {
    work_dir.join(id.as_str())
}
