//! Job identity and lifecycle.
//!
//! These live in `tourcast-core` rather than `tourcast-jobs` because the
//! browser renders job status and `tourcast-jobs` is server-only — it pulls in
//! tokio and the filesystem. They are pure data: no clock, no id generation
//! (both are native-only capabilities), so they cross the wasm boundary
//! cleanly and serialise identically on each side.

use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};

use crate::{Aspect, Attestation, Listing, ModelId};

/// Milliseconds since the unix epoch.
///
/// A plain integer rather than a datetime type: reading the clock differs
/// between the server and wasm, so the host supplies the value and this crate
/// only moves it around.
pub type UnixMillis = i64;

/// Opaque, server-minted job identifier.
///
/// This crate cannot generate one. Random id generation on wasm needs a
/// getrandom backend, and pulling that in would put the browser build at the
/// mercy of a native-only dependency. `tourcast_jobs::JobId::generate` mints
/// them server-side.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct JobId(String);

impl JobId {
    /// Wrap an existing identifier.
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// The identifier as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for JobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Which stage of the pipeline a job is in.
///
/// Mirrors the stages `tourcast build` runs in sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Accepted, not yet started.
    Queued,
    /// The headed browser is walking the space.
    Capturing,
    /// Typst is rendering the end card.
    RenderingCard,
    /// ffmpeg is assembling the final cut.
    Assembling,
    /// Finished successfully.
    Complete,
    /// Finished unsuccessfully.
    Failed,
}

impl Phase {
    /// Whether the job has stopped moving, either way.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed)
    }

    /// Rough fraction complete, for a progress bar.
    pub fn progress(self) -> f32 {
        match self {
            Self::Queued => 0.0,
            // Capture dominates wall-clock, so it owns most of the bar. A bar
            // that jumps to 90% then sits there for four minutes is worse
            // than no bar at all.
            Self::Capturing => 0.10,
            Self::RenderingCard => 0.75,
            Self::Assembling => 0.85,
            Self::Complete | Self::Failed => 1.0,
        }
    }

    /// Text for the UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Capturing => "Capturing walkthrough",
            Self::RenderingCard => "Rendering card",
            Self::Assembling => "Assembling cut",
            Self::Complete => "Complete",
            Self::Failed => "Failed",
        }
    }
}

/// A point-in-time view of a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStatus {
    /// Current stage.
    pub phase: Phase,
    /// Human-readable detail.
    pub detail: String,
    /// When this status was written.
    pub updated_at: UnixMillis,
    /// Path to the finished cut, once there is one.
    pub output: Option<Utf8PathBuf>,
    /// Failure message, when `phase` is [`Phase::Failed`].
    pub error: Option<String>,
}

impl JobStatus {
    /// The status a job has the moment it is accepted.
    pub fn queued(now: UnixMillis) -> Self {
        Self {
            phase: Phase::Queued,
            detail: "Waiting for a capture slot".to_owned(),
            updated_at: now,
            output: None,
            error: None,
        }
    }

    /// Move to a new stage.
    pub fn advance(&mut self, phase: Phase, detail: impl Into<String>, now: UnixMillis) {
        self.phase = phase;
        self.detail = detail.into();
        self.updated_at = now;
    }

    /// Mark the job finished successfully.
    pub fn complete(&mut self, output: Utf8PathBuf, now: UnixMillis) {
        self.phase = Phase::Complete;
        self.detail = "Done".to_owned();
        self.output = Some(output);
        self.error = None;
        self.updated_at = now;
    }

    /// Mark the job failed.
    pub fn fail(&mut self, error: impl Into<String>, now: UnixMillis) {
        self.phase = Phase::Failed;
        self.detail = "Failed".to_owned();
        self.error = Some(error.into());
        self.updated_at = now;
    }
}

/// Everything needed to run a job, plus where it has got to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// Server-minted identifier.
    pub id: JobId,
    /// The space to capture.
    pub model: ModelId,
    /// Output aspect.
    pub aspect: Aspect,
    /// Listing facts for the end card.
    ///
    /// `None` produces footage only: without listing facts there is nothing to
    /// put on a card, and inventing them would be worse than omitting them.
    pub listing: Option<Listing>,
    /// The basis on which this tour is being republished.
    pub rights: Attestation,
    /// When the job was accepted.
    pub created_at: UnixMillis,
    /// Latest status.
    pub status: JobStatus,
}

impl Job {
    /// Accept a new job in the queued state.
    pub fn new(
        id: JobId,
        model: ModelId,
        aspect: Aspect,
        listing: Option<Listing>,
        rights: Attestation,
        now: UnixMillis,
    ) -> Self {
        Self {
            id,
            model,
            aspect,
            listing,
            rights,
            created_at: now,
            status: JobStatus::queued(now),
        }
    }

    /// Whether the finished cut may be published commercially.
    pub fn may_publish(&self) -> bool {
        self.rights.permits_publication()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_phases_are_terminal() {
        assert!(Phase::Complete.is_terminal());
        assert!(Phase::Failed.is_terminal());
        assert!(!Phase::Capturing.is_terminal());
    }

    #[test]
    fn capture_owns_most_of_the_progress_bar() {
        assert!(Phase::Capturing.progress() < 0.25);
        assert!(Phase::RenderingCard.progress() > 0.5);
    }

    #[test]
    fn status_transitions_record_time_and_output() {
        let mut status = JobStatus::queued(0);
        status.advance(Phase::Capturing, "warming up", 10);
        assert_eq!(status.updated_at, 10);

        status.complete("out/cut.mp4".into(), 20);
        assert_eq!(status.phase, Phase::Complete);
        assert_eq!(
            status.output.as_ref().map(|p| p.as_str()),
            Some("out/cut.mp4")
        );
        assert!(status.error.is_none());
    }

    #[test]
    fn failure_records_the_message() {
        let mut status = JobStatus::queued(0);
        status.fail("sidecar exited 1", 5);
        assert_eq!(status.phase, Phase::Failed);
        assert_eq!(status.error.as_deref(), Some("sidecar exited 1"));
    }

    #[test]
    fn a_preview_job_may_not_publish() {
        let job = Job::new(
            JobId::new("j1"),
            ModelId::new("TpHDzFKGCGi").unwrap(),
            Aspect::Vertical,
            None,
            Attestation::PreviewOnly,
            0,
        );
        assert!(!job.may_publish());
    }
}
