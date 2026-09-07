//! Drives the Node/Playwright sidecar in `capture/`.
//!
//! # Why this crate shells out instead of driving a browser directly
//!
//! Matterport renders through WebGL. Headless Chromium has no GPU, so it falls
//! back to SwiftShader software rasterisation: the tour either fails to load or
//! renders at a few frames per second with visible tearing, and the footage is
//! unusable. The sidecar therefore runs **headed**, against a real display.
//!
//! Two consequences follow, and both are load-bearing:
//!
//! * Capture cannot run in CI. There is no display there. Anything in this
//!   crate that would spawn a browser is behind an integration test that is
//!   ignored by default.
//! * [`SidecarConfig`] has no "headless" switch. It is not configurable
//!   because there is no correct value other than headed, and a toggle would
//!   eventually get flipped by someone trying to make CI green.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tourcast_core::{CameraPath, TourRef};

/// Where the sidecar lives and how to run it.
#[derive(Debug, Clone)]
pub struct SidecarConfig {
    /// Path to the `node` binary.
    pub node_bin: PathBuf,
    /// Path to `capture/src/capture.mjs`.
    pub script: PathBuf,
    /// X display to render on.
    ///
    /// The sidecar needs a real display server. On a headless host this can be
    /// an Xvfb display, but note that Xvfb alone still has no GPU: pair it with
    /// a host that exposes one, or accept degraded footage.
    pub display: Option<String>,
}

impl SidecarConfig {
    /// Default layout, relative to the workspace root.
    pub fn from_workspace_root(root: &Path) -> Self {
        Self {
            node_bin: PathBuf::from("node"),
            script: root.join("capture/src/capture.mjs"),
            display: std::env::var("DISPLAY").ok(),
        }
    }
}

/// What to capture.
#[derive(Debug, Clone, Serialize)]
pub struct CaptureRequest {
    /// Showcase URL with capture parameters applied.
    pub url: String,
    /// Route through the space.
    pub path: CameraPath,
    /// Where the sidecar should write the video.
    pub output: PathBuf,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Frames per second.
    pub fps: u32,
}

impl CaptureRequest {
    /// A vertical, social-ready capture of the given tour.
    pub fn social(tour: &TourRef, path: CameraPath, output: PathBuf) -> Self {
        Self {
            url: tour.capture_url(),
            path,
            output,
            width: 1080,
            height: 1920,
            fps: 30,
        }
    }
}

/// A progress line emitted by the sidecar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "event")]
pub enum CaptureProgress {
    /// The browser is up and the tour is loading.
    Loading,
    /// The tour finished loading and the first frame is renderable.
    Ready,
    /// Moving to a waypoint.
    Waypoint {
        /// Zero-based index.
        index: usize,
        /// Total waypoints.
        total: usize,
        /// Waypoint label.
        label: String,
    },
    /// Recording finished; the file is written.
    Finished {
        /// Path the sidecar wrote.
        output: String,
    },
}

/// Why a capture failed.
#[derive(Debug, Error)]
pub enum CaptureError {
    /// The sidecar script is missing.
    #[error("capture sidecar not found at `{0}`; run `npm install` in capture/")]
    SidecarMissing(PathBuf),

    /// No display was available, so the sidecar could only have run headless.
    #[error(
        "no display available: Matterport is WebGL and headless Chromium falls back to \
         SwiftShader, which produces unusable footage. Set DISPLAY to a real or Xvfb display."
    )]
    NoDisplay,

    /// The sidecar could not be started.
    #[error("could not start the capture sidecar: {0}")]
    Spawn(#[source] std::io::Error),

    /// The sidecar exited non-zero.
    #[error("capture sidecar exited with status {status}: {stderr}")]
    SidecarFailed {
        /// Exit status, as reported by the OS.
        status: String,
        /// Whatever the sidecar wrote to stderr.
        stderr: String,
    },

    /// The sidecar finished without reporting an output file.
    #[error("capture sidecar produced no output file")]
    NoOutput,

    /// Reading from the sidecar failed.
    #[error("i/o error talking to the capture sidecar: {0}")]
    Io(#[source] std::io::Error),

    /// The request could not be serialised.
    #[error("could not encode the capture request: {0}")]
    Encode(#[source] serde_json::Error),
}

/// Runs captures via the sidecar.
#[derive(Debug, Clone)]
pub struct Capturer {
    config: SidecarConfig,
}

impl Capturer {
    /// Build a capturer, checking that the sidecar can actually run.
    ///
    /// This fails fast rather than at capture time, because a capture is
    /// minutes of wall-clock that we would rather not spend to discover a
    /// missing display.
    pub fn new(config: SidecarConfig) -> Result<Self, CaptureError> {
        if !config.script.exists() {
            return Err(CaptureError::SidecarMissing(config.script.clone()));
        }
        if config.display.as_deref().unwrap_or("").is_empty() {
            return Err(CaptureError::NoDisplay);
        }
        Ok(Self { config })
    }

    /// Run a capture, streaming progress to `progress`.
    ///
    /// Requires a display. Not runnable in CI; see the module docs.
    pub async fn capture(
        &self,
        request: &CaptureRequest,
        progress: mpsc::Sender<CaptureProgress>,
    ) -> Result<PathBuf, CaptureError> {
        let payload = serde_json::to_string(request).map_err(CaptureError::Encode)?;

        let mut command = Command::new(&self.config.node_bin);
        command
            .arg(&self.config.script)
            // The sidecar also refuses to run headless, but passing the flag
            // explicitly means the intent is visible in `ps` output.
            .arg("--headed")
            .arg("--request")
            .arg(&payload)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(display) = &self.config.display {
            command.env("DISPLAY", display);
        }

        let mut child = command.spawn().map_err(CaptureError::Spawn)?;

        let stdout = child.stdout.take().expect("stdout was piped");
        let mut lines = BufReader::new(stdout).lines();
        let mut output = None;

        while let Some(line) = lines.next_line().await.map_err(CaptureError::Io)? {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<CaptureProgress>(line) {
                Ok(event) => {
                    if let CaptureProgress::Finished { output: path } = &event {
                        output = Some(PathBuf::from(path));
                    }
                    // A closed receiver means the caller stopped caring; that is
                    // not a reason to abandon a capture that is already running.
                    let _ = progress.send(event).await;
                }
                Err(_) => tracing::debug!(target: "tourcast::capture", line, "sidecar output"),
            }
        }

        let status = child.wait().await.map_err(CaptureError::Io)?;
        if !status.success() {
            let stderr = match child.stderr.take() {
                Some(handle) => read_to_string(handle).await,
                None => String::new(),
            };
            return Err(CaptureError::SidecarFailed {
                status: status.to_string(),
                stderr,
            });
        }

        output.ok_or(CaptureError::NoOutput)
    }
}

async fn read_to_string(handle: tokio::process::ChildStderr) -> String {
    let mut buffer = String::new();
    let mut lines = BufReader::new(handle).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        buffer.push_str(&line);
        buffer.push('\n');
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_to_build_without_a_display() {
        let config = SidecarConfig {
            node_bin: PathBuf::from("node"),
            script: PathBuf::from("Cargo.toml"), // exists, so we reach the display check
            display: None,
        };
        assert!(matches!(
            Capturer::new(config),
            Err(CaptureError::NoDisplay)
        ));
    }

    #[test]
    fn reports_a_missing_sidecar_before_checking_the_display() {
        let config = SidecarConfig {
            node_bin: PathBuf::from("node"),
            script: PathBuf::from("definitely/not/here.mjs"),
            display: Some(":0".to_owned()),
        };
        assert!(matches!(
            Capturer::new(config),
            Err(CaptureError::SidecarMissing(_))
        ));
    }

    #[test]
    fn social_capture_is_vertical() {
        let tour = TourRef::from_model_id("SxQL3iGyoDo").unwrap();
        let request = CaptureRequest::social(
            &tour,
            CameraPath::unverified_default(),
            PathBuf::from("out.mp4"),
        );
        assert!(request.height > request.width, "social video is vertical");
    }

    #[test]
    fn progress_events_round_trip_as_json() {
        let event = CaptureProgress::Waypoint {
            index: 1,
            total: 5,
            label: "Second stop".to_owned(),
        };
        let encoded = serde_json::to_string(&event).unwrap();
        assert_eq!(
            serde_json::from_str::<CaptureProgress>(&encoded).unwrap(),
            event
        );
    }

    #[test]
    fn parses_a_finished_event_from_the_sidecar() {
        let line = r#"{"event":"finished","output":"/tmp/out.mp4"}"#;
        assert_eq!(
            serde_json::from_str::<CaptureProgress>(line).unwrap(),
            CaptureProgress::Finished {
                output: "/tmp/out.mp4".to_owned()
            }
        );
    }
}
