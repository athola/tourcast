//! Camera paths through a space.

use serde::{Deserialize, Serialize};

/// How the camera accelerates between two waypoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    /// Constant speed. Reads as mechanical on long moves.
    Linear,
    /// Ease in and out. The default; closest to a handheld walkthrough.
    #[default]
    Smooth,
    /// Hold, then move quickly. Useful for reveals.
    Snap,
}

/// A single stop on a camera path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waypoint {
    /// Human-readable name, shown in the UI and in card overlays.
    pub label: String,

    /// Matterport sweep ID to move to, when a specific one is known.
    ///
    /// `None` means "advance along the tour's own default ordering", which is
    /// what the unverified default path relies on.
    pub sweep: Option<String>,

    /// How long to hold at this waypoint, in milliseconds.
    pub dwell_ms: u32,

    /// How to travel *to* this waypoint from the previous one.
    pub easing: Easing,
}

impl Waypoint {
    /// A waypoint that advances along the tour's own ordering.
    pub fn advance(label: impl Into<String>, dwell_ms: u32) -> Self {
        Self {
            label: label.into(),
            sweep: None,
            dwell_ms,
            easing: Easing::Smooth,
        }
    }
}

/// Where a camera path came from, and therefore how much to trust it.
///
/// This exists because the default path below has never been checked against a
/// real tour. Encoding that in the type means the UI and the capture sidecar
/// cannot silently treat a guess as a verified path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Provenance {
    /// Someone opened the tour and confirmed this ordering.
    Verified {
        /// Model ID the path was confirmed against.
        model_id: String,
    },
    /// Structural guess. Not confirmed against any tour.
    Unverified {
        /// Why it has not been confirmed.
        reason: String,
    },
}

impl Provenance {
    /// Whether this path has been checked against a real tour.
    pub fn is_verified(&self) -> bool {
        matches!(self, Provenance::Verified { .. })
    }
}

/// An ordered walk through a space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraPath {
    /// Name shown in the UI.
    pub name: String,
    /// Stops, in order.
    pub waypoints: Vec<Waypoint>,
    /// How much to trust the ordering.
    pub provenance: Provenance,
}

impl CameraPath {
    /// Total dwell time, excluding travel between waypoints.
    pub fn total_dwell_ms(&self) -> u64 {
        self.waypoints.iter().map(|w| u64::from(w.dwell_ms)).sum()
    }

    /// The fallback path used when the caller has not supplied one.
    ///
    /// # This path is a guess
    ///
    /// Nobody has opened the reference tour to check its room order, so this
    /// deliberately does *not* name rooms. It advances along whatever ordering
    /// the tour itself defines and holds for a fixed interval, which produces
    /// usable-but-generic footage for any space. Replace it with a
    /// [`Provenance::Verified`] path once someone has actually walked the tour.
    pub fn unverified_default() -> Self {
        Self {
            name: "Default walkthrough (unverified)".to_owned(),
            waypoints: vec![
                Waypoint::advance("Entry", 2_500),
                Waypoint::advance("Second stop", 2_000),
                Waypoint::advance("Third stop", 2_000),
                Waypoint::advance("Fourth stop", 2_000),
                Waypoint::advance("Final stop", 3_000),
            ],
            provenance: Provenance::Unverified {
                reason: "Room order has not been checked against the reference tour.".to_owned(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_path_is_marked_unverified() {
        let path = CameraPath::unverified_default();
        assert!(
            !path.provenance.is_verified(),
            "the default path is a guess and must not claim otherwise"
        );
    }

    #[test]
    fn default_path_names_no_rooms() {
        // Naming rooms would imply knowledge of the reference tour we do not have.
        let path = CameraPath::unverified_default();
        for room in ["kitchen", "bedroom", "bathroom", "living"] {
            for waypoint in &path.waypoints {
                assert!(
                    !waypoint.label.to_ascii_lowercase().contains(room),
                    "default path must not guess at room names, found `{}`",
                    waypoint.label
                );
            }
        }
    }

    #[test]
    fn dwell_totals_across_waypoints() {
        let path = CameraPath::unverified_default();
        assert_eq!(path.total_dwell_ms(), 11_500);
    }
}
