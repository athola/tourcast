//! Job identity and lifecycle.
//!
//! A capture takes minutes, which is far past any sane HTTP request timeout, so
//! the unit of work is a job with an ID the client polls rather than a request
//! the client waits on.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{camera::CameraPath, card::CardSpec, rights::Attestation, tour::TourRef, UnixMillis};

/// Opaque job identifier.
///
/// Minted by the server. This crate deliberately cannot generate one: random ID
/// generation on wasm needs a getrandom backend, and pulling that in would put
/// the browser build at the mercy of a native-only dependency.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct JobId(String);

impl JobId {
    /// Wrap an already-generated identifier.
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

/// Where a job has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    /// Accepted, not yet started.
    Queued,
    /// The headed browser is walking the space.
    Capturing,
    /// Typst is rendering cards.
    RenderingCards,
    /// ffmpeg is assembling the timeline.
    Assembling,
    /// Finished successfully.
    Complete,
    /// Finished unsuccessfully.
    Failed,
}

impl JobPhase {
    /// Whether the job has stopped moving, either way.
    pub fn is_terminal(self) -> bool {
        matches!(self, JobPhase::Complete | JobPhase::Failed)
    }

    /// Rough fraction complete, for a progress bar.
    pub fn progress(self) -> f32 {
        match self {
            JobPhase::Queued => 0.0,
            // Capture dominates wall-clock time, so it owns most of the bar.
            JobPhase::Capturing => 0.15,
            JobPhase::RenderingCards => 0.70,
            JobPhase::Assembling => 0.85,
            JobPhase::Complete | JobPhase::Failed => 1.0,
        }
    }

    /// Text for the UI.
    pub fn label(self) -> &'static str {
        match self {
            JobPhase::Queued => "Queued",
            JobPhase::Capturing => "Capturing walkthrough",
            JobPhase::RenderingCards => "Rendering cards",
            JobPhase::Assembling => "Assembling video",
            JobPhase::Complete => "Complete",
            JobPhase::Failed => "Failed",
        }
    }
}

/// A point-in-time view of a job, safe to serialise to the browser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStatus {
    /// Current phase.
    pub phase: JobPhase,
    /// Human-readable detail, e.g. "waypoint 3 of 5".
    pub detail: String,
    /// When this status was written.
    pub updated_at: UnixMillis,
    /// Path to the finished video, relative to the output root.
    pub output: Option<String>,
    /// Failure message, when `phase` is [`JobPhase::Failed`].
    pub error: Option<String>,
}

impl JobStatus {
    /// The status a job has the moment it is accepted.
    pub fn queued(now: UnixMillis) -> Self {
        Self {
            phase: JobPhase::Queued,
            detail: "Waiting for a capture slot".to_owned(),
            updated_at: now,
            output: None,
            error: None,
        }
    }

    /// Move to a new phase.
    pub fn advance(&mut self, phase: JobPhase, detail: impl Into<String>, now: UnixMillis) {
        self.phase = phase;
        self.detail = detail.into();
        self.updated_at = now;
    }

    /// Mark the job finished successfully.
    pub fn complete(&mut self, output: impl Into<String>, now: UnixMillis) {
        self.phase = JobPhase::Complete;
        self.detail = "Done".to_owned();
        self.output = Some(output.into());
        self.error = None;
        self.updated_at = now;
    }

    /// Mark the job failed.
    pub fn fail(&mut self, error: impl Into<String>, now: UnixMillis) {
        self.phase = JobPhase::Failed;
        self.detail = "Failed".to_owned();
        self.error = Some(error.into());
        self.updated_at = now;
    }
}

/// A capture-and-render request, plus everything needed to run it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// Server-minted identifier.
    pub id: JobId,
    /// The space to capture.
    pub tour: TourRef,
    /// Route through the space.
    pub path: CameraPath,
    /// Cards to cut in.
    pub cards: Vec<CardSpec>,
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
        tour: TourRef,
        path: CameraPath,
        cards: Vec<CardSpec>,
        rights: Attestation,
        now: UnixMillis,
    ) -> Result<Self, JobError> {
        for (i, a) in cards.iter().enumerate() {
            for b in &cards[i + 1..] {
                if a.overlaps(b) {
                    return Err(JobError::OverlappingCards {
                        first: a.headline.clone(),
                        second: b.headline.clone(),
                    });
                }
            }
        }

        if path.waypoints.is_empty() {
            return Err(JobError::EmptyPath);
        }

        Ok(Self {
            id,
            tour,
            path,
            cards,
            rights,
            created_at: now,
            status: JobStatus::queued(now),
        })
    }

    /// Whether the finished render may be published commercially.
    pub fn may_publish(&self) -> bool {
        self.rights.permits_publication()
    }
}

/// Why a job could not be accepted or run.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum JobError {
    /// Two cards would be on screen simultaneously.
    #[error("cards `{first}` and `{second}` overlap in the timeline")]
    OverlappingCards {
        /// Headline of the earlier card.
        first: String,
        /// Headline of the later card.
        second: String,
    },

    /// The camera path had no waypoints.
    #[error("the camera path has no waypoints")]
    EmptyPath,

    /// No job with the given ID exists.
    #[error("no job with id `{0}`")]
    NotFound(JobId),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardKind;

    fn tour() -> TourRef {
        TourRef::from_model_id("SxQL3iGyoDo").unwrap()
    }

    fn card(at_ms: u64, duration_ms: u32, headline: &str) -> CardSpec {
        CardSpec {
            kind: CardKind::Stat,
            headline: headline.to_owned(),
            subhead: None,
            at_ms,
            duration_ms,
        }
    }

    #[test]
    fn accepts_a_well_formed_job() {
        let job = Job::new(
            JobId::new("job-1"),
            tour(),
            CameraPath::unverified_default(),
            vec![card(0, 2_000, "a"), card(4_000, 2_000, "b")],
            Attestation::PreviewOnly,
            1_000,
        )
        .unwrap();
        assert_eq!(job.status.phase, JobPhase::Queued);
    }

    #[test]
    fn rejects_overlapping_cards() {
        let err = Job::new(
            JobId::new("job-1"),
            tour(),
            CameraPath::unverified_default(),
            vec![card(0, 5_000, "a"), card(1_000, 5_000, "b")],
            Attestation::PreviewOnly,
            1_000,
        )
        .unwrap_err();
        assert!(matches!(err, JobError::OverlappingCards { .. }));
    }

    #[test]
    fn rejects_empty_camera_path() {
        let empty = CameraPath {
            name: "empty".to_owned(),
            waypoints: vec![],
            provenance: crate::camera::Provenance::Unverified {
                reason: "test".to_owned(),
            },
        };
        let err = Job::new(
            JobId::new("job-1"),
            tour(),
            empty,
            vec![],
            Attestation::PreviewOnly,
            1_000,
        )
        .unwrap_err();
        assert_eq!(err, JobError::EmptyPath);
    }

    #[test]
    fn preview_jobs_may_not_publish() {
        let job = Job::new(
            JobId::new("job-1"),
            tour(),
            CameraPath::unverified_default(),
            vec![],
            Attestation::PreviewOnly,
            1_000,
        )
        .unwrap();
        assert!(!job.may_publish());
    }

    #[test]
    fn terminal_phases_are_terminal() {
        assert!(JobPhase::Complete.is_terminal());
        assert!(JobPhase::Failed.is_terminal());
        assert!(!JobPhase::Capturing.is_terminal());
    }

    #[test]
    fn status_transitions_record_time_and_output() {
        let mut status = JobStatus::queued(0);
        status.advance(JobPhase::Capturing, "waypoint 1 of 5", 10);
        assert_eq!(status.updated_at, 10);

        status.complete("out/job-1.mp4", 20);
        assert_eq!(status.phase, JobPhase::Complete);
        assert_eq!(status.output.as_deref(), Some("out/job-1.mp4"));
        assert!(status.error.is_none());
    }

    #[test]
    fn failure_records_the_message() {
        let mut status = JobStatus::queued(0);
        status.fail("sidecar exited with code 1", 5);
        assert_eq!(status.phase, JobPhase::Failed);
        assert_eq!(status.error.as_deref(), Some("sidecar exited with code 1"));
    }
}
