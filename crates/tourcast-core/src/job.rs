//! Job identity and lifecycle: plain data the browser can render. The clock
//! and id generation are native-only and live in `tourcast-jobs`.

use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};

use crate::{Aspect, Attestation, Listing, ModelId};

/// Milliseconds since the unix epoch, supplied by the caller.
pub type UnixMillis = i64;

/// Opaque, server-minted job identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(String);

impl JobId {
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for JobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Queued,
    Capturing,
    RenderingCard,
    Assembling,
    Complete,
    Failed,
}

impl Phase {
    /// Whether the job has stopped moving, either way.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed)
    }

    /// Rough fraction complete. Capture dominates wall-clock, so it owns most
    /// of the bar.
    pub fn progress(self) -> f32 {
        match self {
            Self::Queued => 0.0,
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
    pub phase: Phase,
    pub updated_at: UnixMillis,
    /// The finished cut, when `phase` is [`Phase::Complete`].
    pub output: Option<Utf8PathBuf>,
    /// Failure message, when `phase` is [`Phase::Failed`].
    pub error: Option<String>,
}

impl JobStatus {
    pub fn queued(now: UnixMillis) -> Self {
        Self {
            phase: Phase::Queued,
            updated_at: now,
            output: None,
            error: None,
        }
    }

    pub fn advance(&mut self, phase: Phase, now: UnixMillis) {
        self.phase = phase;
        self.updated_at = now;
    }

    pub fn complete(&mut self, output: Utf8PathBuf, now: UnixMillis) {
        self.advance(Phase::Complete, now);
        self.output = Some(output);
    }

    pub fn fail(&mut self, error: impl Into<String>, now: UnixMillis) {
        self.advance(Phase::Failed, now);
        self.error = Some(error.into());
    }
}

/// Everything needed to run a job, plus where it has got to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub model: ModelId,
    pub aspect: Aspect,
    /// Listing facts for the end card. `None` produces a cut without one.
    pub listing: Option<Listing>,
    pub rights: Attestation,
    pub created_at: UnixMillis,
    pub status: JobStatus,
}

impl Job {
    /// A new job in the queued state.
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

    /// Whether the finished cut may be published. Gate every output path on
    /// this.
    pub fn may_publish(&self) -> bool {
        self.rights.permits_publication()
    }
}
