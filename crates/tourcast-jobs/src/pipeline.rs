//! The capture → cards → assemble pipeline.

use std::path::PathBuf;

use thiserror::Error;
use tokio::sync::mpsc;
use tourcast_capture::{CaptureError, CaptureRequest, Capturer, SidecarConfig};
use tourcast_cards::{CardError, CardRenderer};
use tourcast_core::{Job, JobPhase};
use tourcast_render::{Assembler, Overlay, RenderError};

use crate::ProgressHandle;

/// Why a pipeline run failed.
#[derive(Debug, Error)]
pub enum PipelineError {
    /// The walkthrough capture failed.
    #[error(transparent)]
    Capture(#[from] CaptureError),

    /// A card failed to render.
    #[error(transparent)]
    Cards(#[from] CardError),

    /// Assembly failed.
    #[error(transparent)]
    Render(#[from] RenderError),

    /// The run was abandoned.
    #[error("job was cancelled")]
    Cancelled,
}

/// Runs a job end to end.
///
/// A trait so the queue can be tested without a browser: capture needs a real
/// display and therefore cannot run in CI, but the queue's own semantics can
/// and should be tested there.
pub trait Pipeline: Send + Sync + 'static {
    /// Run `job`, reporting progress, and return the output path on success.
    fn run(
        &self,
        job: Job,
        progress: ProgressHandle,
    ) -> impl std::future::Future<Output = Result<String, PipelineError>> + Send;
}

/// The real pipeline: headed capture, Typst cards, ffmpeg assembly.
#[derive(Debug, Clone)]
pub struct TourcastPipeline {
    sidecar: SidecarConfig,
    cards: CardRenderer,
    assembler: Assembler,
    work_dir: PathBuf,
}

impl TourcastPipeline {
    /// Build a pipeline rooted at the workspace.
    pub fn new(workspace_root: &std::path::Path, work_dir: impl Into<PathBuf>) -> Self {
        Self {
            sidecar: SidecarConfig::from_workspace_root(workspace_root),
            cards: CardRenderer::from_workspace_root(workspace_root),
            assembler: Assembler::default(),
            work_dir: work_dir.into(),
        }
    }
}

impl Pipeline for TourcastPipeline {
    async fn run(&self, job: Job, progress: ProgressHandle) -> Result<String, PipelineError> {
        let job_dir = self.work_dir.join(job.id.as_str());
        let footage_path = job_dir.join("walkthrough.mp4");

        progress
            .advance(JobPhase::Capturing, "Starting the browser")
            .await;

        // Built here rather than at construction time so a missing display is
        // reported against the job that needed it.
        let capturer = Capturer::new(self.sidecar.clone())?;
        let request = CaptureRequest::social(&job.tour, job.path.clone(), footage_path.clone());

        let (tx, mut rx) = mpsc::channel(16);
        let reporter = {
            let progress = progress.clone();
            tokio::spawn(async move {
                while let Some(event) = rx.recv().await {
                    if let tourcast_capture::CaptureProgress::Waypoint {
                        index,
                        total,
                        label,
                    } = event
                    {
                        progress
                            .advance(
                                JobPhase::Capturing,
                                format!("Waypoint {} of {total}: {label}", index + 1),
                            )
                            .await;
                    }
                }
            })
        };

        let footage = capturer.capture(&request, tx).await?;
        let _ = reporter.await;

        progress
            .advance(JobPhase::RenderingCards, "Rendering cards")
            .await;
        let images = self
            .cards
            .render_all(&job.cards, &job.rights, &job_dir.join("cards"))
            .await?;

        progress
            .advance(JobPhase::Assembling, "Assembling video")
            .await;
        let overlays: Vec<Overlay> = job
            .cards
            .iter()
            .zip(images)
            .map(|(spec, image)| Overlay::from_spec(spec, image))
            .collect();

        let output = job_dir.join("tourcast.mp4");
        let finished = self
            .assembler
            .assemble(&footage, &overlays, &output)
            .await?;

        Ok(finished.display().to_string())
    }
}
