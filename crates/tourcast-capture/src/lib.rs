//! Drives the Playwright sidecar in `capture/` and returns the raw footage.
//!
//! Why a Node sidecar instead of driving Chrome from Rust: Matterport is a
//! heavy WebGL app, and the mature CDP story for this is Playwright. The
//! Rust options (chromiumoxide, thirtyfour) work, but none of them give you
//! Playwright's video recording or its handling of GPU-backed pages without
//! meaningful extra work. The sidecar is ~100 lines of TypeScript and is
//! typechecked in CI, so the seam is cheap.

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tourcast_core::{Aspect, ModelId, ShowcaseOptions};

/// Compiled sidecar entry point, relative to the workspace root.
const SIDECAR: &str = "capture/dist/record.js";

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("the capture sidecar exited with status {0}")]
    SidecarFailed(i32),
    #[error(
        "no display available: Matterport is WebGL and headless Chromium falls back to \
         SwiftShader, which produces unusable footage. Set DISPLAY to a real or Xvfb display."
    )]
    NoDisplay,
    #[error("capture sidecar not built at `{0}`; run `make sidecar-build`")]
    SidecarMissing(String),
    #[error("the sidecar produced no video file")]
    NoOutput,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// One beat of the camera path.
///
/// Deliberately coarse. Matterport moves sweep to sweep, so there is no
/// point modelling continuous camera position -- you move, you stop, you
/// rotate, you hold.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Beat {
    /// Hold the current frame. Use after arriving in a room.
    Hold { seconds: f32 },
    /// Advance one sweep toward the current heading.
    Advance { seconds: f32 },
    /// Rotate smoothly. Positive is clockwise.
    Rotate { seconds: f32, clockwise: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureRequest {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub out_dir: Utf8PathBuf,
    pub beats: Vec<Beat>,
    /// Seconds to wait for geometry and textures before the first beat.
    pub warmup_seconds: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CaptureResult {
    pub video_path: Utf8PathBuf,
    /// Wall-clock length of the camera path, excluding load and warmup.
    pub duration_seconds: f32,
    /// Offset from the start of the recording to the first beat.
    ///
    /// Playwright starts recording when the browser context is created, so the
    /// file opens on page load and a fixed warmup -- a loading screen and a
    /// static frame, around half a minute of it. Assembly trims this much off
    /// the head; a hardcoded guess here puts a loading screen at the front of
    /// the finished cut.
    pub beats_started_at_seconds: f32,
}

/// Whether a camera path has been checked against a real tour.
///
/// [`default_walkthrough`] is a structural guess: nobody has opened the
/// reference tour to confirm its room order. Making that explicit keeps a
/// guess from being presented to an operator as a verified route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Provenance {
    /// Someone walked this tour and confirmed the ordering.
    Verified {
        /// Model id the path was confirmed against.
        model_id: String,
    },
    /// Structural guess, not confirmed against any tour.
    Unverified {
        /// Why it has not been confirmed.
        reason: String,
    },
}

impl Provenance {
    /// Whether the ordering has been checked against a real tour.
    pub fn is_verified(&self) -> bool {
        matches!(self, Self::Verified { .. })
    }
}

/// Provenance of [`default_walkthrough`].
///
/// Separate from the beats themselves so the beats stay a plain `Vec<Beat>`
/// for callers that do not care.
pub fn default_walkthrough_provenance() -> Provenance {
    Provenance::Unverified {
        reason: "Room order has not been checked against the reference tour.".to_owned(),
    }
}

/// A camera path that opens on the dollhouse, enters through the front
/// door, and walks a loop. See `.claude/skills/matterport-capture` for why
/// this shape and not another.
///
/// # This ordering is a guess
///
/// The beat *shape* -- hold, rotate, advance, hold -- is deliberate and
/// matches how Matterport moves. The specific ordering is not: nobody has
/// opened the reference tour to check its room order. It is deliberately
/// expressed as relative moves rather than named rooms, so it degrades to
/// generic-but-usable footage on any space. See
/// [`default_walkthrough_provenance`].
pub fn default_walkthrough() -> Vec<Beat> {
    vec![
        Beat::Hold { seconds: 6.0 },
        Beat::Rotate {
            seconds: 1.6,
            clockwise: true,
        },
        Beat::Hold { seconds: 2.0 },
        Beat::Advance { seconds: 1.2 },
        Beat::Hold { seconds: 2.0 },
        Beat::Advance { seconds: 1.2 },
        Beat::Rotate {
            seconds: 1.0,
            clockwise: false,
        },
        Beat::Hold { seconds: 3.0 },
        Beat::Advance { seconds: 1.2 },
        Beat::Advance { seconds: 1.2 },
        Beat::Rotate {
            seconds: 0.9,
            clockwise: true,
        },
        Beat::Hold { seconds: 3.5 },
        Beat::Advance { seconds: 1.2 },
        Beat::Hold { seconds: 2.0 },
        Beat::Advance { seconds: 1.2 },
        Beat::Rotate {
            seconds: 0.8,
            clockwise: false,
        },
        Beat::Hold { seconds: 2.5 },
        Beat::Advance { seconds: 1.2 },
        Beat::Advance { seconds: 1.2 },
        Beat::Rotate {
            seconds: 1.0,
            clockwise: true,
        },
        Beat::Hold { seconds: 4.0 },
    ]
}

pub async fn capture(
    id: &ModelId,
    options: &ShowcaseOptions,
    aspect: Aspect,
    beats: Vec<Beat>,
    out_dir: &Utf8Path,
) -> Result<CaptureResult, CaptureError> {
    // Checked before spawning: a capture is minutes of wall-clock, and
    // discovering a missing display halfway through wastes all of it.
    if cfg!(target_os = "linux")
        && std::env::var("DISPLAY")
            .unwrap_or_default()
            .trim()
            .is_empty()
    {
        return Err(CaptureError::NoDisplay);
    }

    // The sidecar is TypeScript and runs from its compiled output, so a fresh
    // checkout has no `dist/` until `npm run build` has run. Checked here so
    // the failure names the fix instead of surfacing as a node module error.
    if !std::path::Path::new(SIDECAR).exists() {
        return Err(CaptureError::SidecarMissing(SIDECAR.to_owned()));
    }

    let (width, height) = aspect.dimensions();
    let request = CaptureRequest {
        url: options.to_url(id),
        width,
        height,
        out_dir: out_dir.to_owned(),
        beats,
        warmup_seconds: 25.0,
    };

    let payload = serde_json::to_string(&request)?;
    tracing::info!(url = %request.url, "starting capture");

    let output = Command::new("node")
        .arg(SIDECAR)
        .arg("--request")
        .arg(&payload)
        .output()
        .await?;

    if !output.status.success() {
        return Err(CaptureError::SidecarFailed(
            output.status.code().unwrap_or(-1),
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().last().ok_or(CaptureError::NoOutput)?;
    Ok(serde_json::from_str(line)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_walkthrough_is_marked_unverified() {
        assert!(
            !default_walkthrough_provenance().is_verified(),
            "the default path is a guess and must not claim otherwise"
        );
    }

    #[test]
    fn the_default_walkthrough_opens_on_a_hold() {
        // The dollhouse fly-in is the best opening shot the viewer gets, so
        // the path must not start by moving.
        assert!(matches!(
            default_walkthrough().first(),
            Some(Beat::Hold { .. })
        ));
    }

    #[test]
    fn a_sidecar_result_line_deserializes() {
        // Guards the JSON seam between record.ts and this crate: the sidecar
        // prints exactly this shape on its last stdout line.
        let line = r#"{"video_path":"out/capture/x.webm","duration_seconds":39.9,"beats_started_at_seconds":27.4}"#;
        let result: CaptureResult = serde_json::from_str(line).unwrap();
        assert_eq!(result.video_path.as_str(), "out/capture/x.webm");
        assert!((result.beats_started_at_seconds - 27.4).abs() < f32::EPSILON);
    }

    #[test]
    fn the_default_walkthrough_runs_about_forty_seconds() {
        // Sanity bound on the camera path: long enough to read the rooms,
        // short enough for a social cut. The voiceover script and SRT in
        // assets/ are timed against this.
        let total: f32 = default_walkthrough()
            .iter()
            .map(|b| match b {
                Beat::Hold { seconds }
                | Beat::Advance { seconds }
                | Beat::Rotate { seconds, .. } => *seconds,
            })
            .sum();
        assert!((35.0..45.0).contains(&total), "camera path is {total}s");
    }

    #[test]
    fn the_sidecar_path_points_at_compiled_output() {
        // Not `src/record.ts`: node runs the tsc output, and `make
        // sidecar-build` is what produces it.
        assert!(
            SIDECAR.ends_with(".js"),
            "node cannot run the TypeScript source"
        );
    }

    #[test]
    fn beats_round_trip_as_json() {
        let beats = default_walkthrough();
        let encoded = serde_json::to_string(&beats).unwrap();
        let decoded: Vec<Beat> = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.len(), beats.len());
    }
}
