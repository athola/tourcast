//! Drives the Playwright sidecar in `capture/` and returns the raw footage.

pub mod model;

use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tourcast_core::{Aspect, ModelId};

/// Compiled sidecar entry point, relative to the workspace root.
const SIDECAR: &str = "capture/dist/record.js";
const SIDECAR_SRC: &str = "capture/src/record.ts";

/// Seconds to wait for geometry and textures before the first beat.
const WARMUP_SECONDS: f32 = 25.0;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("the capture sidecar exited {code}: {stderr}")]
    SidecarFailed { code: i32, stderr: String },
    #[error(
        "no display available: Matterport is WebGL and headless Chromium falls back to \
         SwiftShader, which produces unusable footage. Set DISPLAY to a display with a GPU."
    )]
    NoDisplay,
    #[error("capture sidecar not built at `{SIDECAR}`; run `make sidecar-build`")]
    SidecarMissing,
    #[error("`{SIDECAR}` is older than `{SIDECAR_SRC}`; run `make sidecar-build`")]
    SidecarStale,
    #[error("the sidecar reported no result")]
    NoOutput,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// One beat of the camera path. Coarse because Matterport moves sweep to
/// sweep: there is no continuous camera position to model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Beat {
    Hold {
        seconds: f32,
    },
    /// Advance one sweep toward the current heading.
    Advance {
        seconds: f32,
    },
    Rotate {
        seconds: f32,
        clockwise: bool,
    },
}

fn hold(seconds: f32) -> Beat {
    Beat::Hold { seconds }
}

fn advance() -> Beat {
    Beat::Advance { seconds: 1.2 }
}

fn rotate(seconds: f32, clockwise: bool) -> Beat {
    Beat::Rotate { seconds, clockwise }
}

#[derive(Serialize)]
struct CaptureRequest<'a> {
    url: String,
    width: u32,
    height: u32,
    out_dir: &'a Utf8Path,
    beats: Vec<Beat>,
    warmup_seconds: f32,
}

#[derive(Debug, Deserialize)]
pub struct CaptureResult {
    pub video_path: Utf8PathBuf,
    /// Length of the camera path, excluding load and warmup.
    pub duration_seconds: f32,
    /// Offset of the first beat in the file. Everything before it is a loading
    /// screen, so assembly trims this much off the head.
    pub beats_started_at_seconds: f32,
}

/// Where a camera path came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Provenance {
    /// Built from, or checked against, this model.
    Verified { model_id: String },
    /// A guess, not checked against any tour.
    Unverified { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraPath {
    pub provenance: Provenance,
    pub beats: Vec<Beat>,
}

impl CameraPath {
    /// The built-in path: about 40 seconds, opening on the dollhouse. The
    /// voiceover and captions in `assets/` are timed against it.
    ///
    /// Nobody has checked it against a tour, so it uses relative moves rather
    /// than assuming a room order.
    pub fn unverified_default() -> Self {
        Self {
            provenance: Provenance::Unverified {
                reason: "Room order has not been checked against any tour.".to_owned(),
            },
            beats: vec![
                hold(6.0),
                rotate(1.6, true),
                hold(2.0),
                advance(),
                hold(2.0),
                advance(),
                rotate(1.0, false),
                hold(3.0),
                advance(),
                advance(),
                rotate(0.9, true),
                hold(3.5),
                advance(),
                hold(2.0),
                advance(),
                rotate(0.8, false),
                hold(2.5),
                advance(),
                advance(),
                rotate(1.0, true),
                hold(4.0),
            ],
        }
    }

    /// Whether this path is verified for `model` in particular. Room order
    /// belongs to one space, so another tour's path does not count.
    pub fn is_verified_for(&self, model: &ModelId) -> bool {
        matches!(&self.provenance, Provenance::Verified { model_id } if model_id == model.as_str())
    }
}

/// Refuse to run a build older than its source: the capture would succeed,
/// minutes later, having run the previous version.
///
/// Unreadable timestamps count as fresh; they are no reason to block a capture.
fn check_sidecar_fresh(src: &Path, dist: &Path) -> Result<(), CaptureError> {
    let modified = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    match (modified(src), modified(dist)) {
        (Some(src), Some(dist)) if src > dist => Err(CaptureError::SidecarStale),
        _ => Ok(()),
    }
}

/// Record `beats` on the given tour. Takes minutes and needs a display with a
/// GPU behind it.
pub async fn capture(
    id: &ModelId,
    aspect: Aspect,
    beats: Vec<Beat>,
    out_dir: &Utf8Path,
) -> Result<CaptureResult, CaptureError> {
    // Everything that can be checked is checked before minutes are spent.
    let has_display = std::env::var("DISPLAY").is_ok_and(|d| !d.trim().is_empty());
    if cfg!(target_os = "linux") && !has_display {
        return Err(CaptureError::NoDisplay);
    }
    if !Path::new(SIDECAR).exists() {
        return Err(CaptureError::SidecarMissing);
    }
    check_sidecar_fresh(Path::new(SIDECAR_SRC), Path::new(SIDECAR))?;

    let (width, height) = aspect.dimensions();
    let request = CaptureRequest {
        url: id.capture_url(),
        width,
        height,
        out_dir,
        beats,
        warmup_seconds: WARMUP_SECONDS,
    };
    tracing::info!(url = %request.url, "starting capture");

    let output = Command::new("node")
        .args([SIDECAR, "--request", &serde_json::to_string(&request)?])
        .output()
        .await?;
    if !output.status.success() {
        return Err(CaptureError::SidecarFailed {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().last().ok_or(CaptureError::NoOutput)?;
    Ok(serde_json::from_str(line)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn the_default_path_is_unverified_opens_on_a_hold_and_runs_forty_seconds() {
        let path = CameraPath::unverified_default();
        assert!(!path.is_verified_for(&ModelId::new("TpHDzFKGCGi").unwrap()));
        assert!(matches!(path.beats[0], Beat::Hold { .. }));

        let total: f32 = path
            .beats
            .iter()
            .map(|b| match b {
                Beat::Hold { seconds }
                | Beat::Advance { seconds }
                | Beat::Rotate { seconds, .. } => seconds,
            })
            .sum();
        assert!((35.0..45.0).contains(&total), "camera path is {total}s");
    }

    #[test]
    fn a_path_verified_for_another_tour_does_not_count() {
        let path = CameraPath {
            provenance: Provenance::Verified {
                model_id: "SxQL3iGyoDo".to_owned(),
            },
            beats: vec![],
        };
        assert!(path.is_verified_for(&ModelId::new("SxQL3iGyoDo").unwrap()));
        assert!(!path.is_verified_for(&ModelId::new("TpHDzFKGCGi").unwrap()));
    }

    #[test]
    fn only_a_build_older_than_its_source_is_stale() {
        let dir = std::env::temp_dir().join(format!("tourcast-capture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let touch = |name: &str, age: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
            path
        };
        let (older, newer) = (touch("older", 60), touch("newer", 0));

        assert!(matches!(
            check_sidecar_fresh(&newer, &older),
            Err(CaptureError::SidecarStale)
        ));
        assert!(check_sidecar_fresh(&older, &newer).is_ok());
        assert!(check_sidecar_fresh(&dir.join("absent"), &newer).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sidecar_result_line_deserializes() {
        // The exact shape record.ts prints on its last stdout line.
        let line = r#"{"video_path":"out/capture/x.webm","duration_seconds":39.9,"beats_started_at_seconds":27.4}"#;
        let result: CaptureResult = serde_json::from_str(line).unwrap();
        assert_eq!(result.video_path, "out/capture/x.webm");
    }
}
