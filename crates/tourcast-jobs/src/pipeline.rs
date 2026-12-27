//! The capture → render → assemble pipeline.

use camino::Utf8PathBuf;
use tourcast_capture::{CameraPath, CaptureError};
use tourcast_core::{Job, Phase};
use tourcast_render::{Card, RenderError};
use tourcast_video::{AssembleRequest, VideoError};

use crate::ProgressHandle;

#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error("i/o error running the pipeline: {0}")]
    Io(#[from] std::io::Error),
}

/// Runs a job end to end. A trait so the queue can be tested in CI, where
/// capture cannot run.
pub trait Pipeline: Send + Sync + 'static {
    /// Run `job`, reporting progress, and return the finished cut.
    fn run(
        &self,
        job: Job,
        progress: &ProgressHandle,
    ) -> impl Future<Output = Result<Utf8PathBuf, PipelineError>> + Send;
}

/// The real pipeline: headed capture, Typst card, ffmpeg assembly.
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
    async fn run(&self, job: Job, progress: &ProgressHandle) -> Result<Utf8PathBuf, PipelineError> {
        let job_dir = self.work_dir.join(job.id.as_str());
        tokio::fs::create_dir_all(&job_dir).await?;

        progress.advance(Phase::Capturing).await;
        let footage = tourcast_capture::capture(
            &job.model,
            job.aspect,
            CameraPath::unverified_default().beats,
            &job_dir.join("capture"),
        )
        .await?;

        let end_card = match &job.listing {
            Some(listing) => {
                progress.advance(Phase::RenderingCard).await;
                let card = job_dir.join("endcard.png");
                tourcast_render::render(Card::End, listing, job.aspect, &card).await?;
                Some(card)
            }
            None => None,
        };

        progress.advance(Phase::Assembling).await;
        let cut = job_dir.join("cut.mp4");
        tourcast_video::assemble(
            &AssembleRequest {
                footage: footage.video_path,
                end_card,
                end_card_seconds: tourcast_video::END_CARD_SECONDS,
                voiceover: None,
                captions: None,
                aspect: job.aspect,
                trim_head_seconds: footage.beats_started_at_seconds,
                watermark: !job.may_publish(),
            },
            &cut,
        )
        .await?;
        Ok(cut)
    }
}
