//! Drives the Playwright sidecar in `capture/` and returns the raw footage.

pub mod model;

use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tourcast_core::{Aspect, ModelId};

/// Compiled sidecar entry point, relative to the workspace root.
const SIDECAR: &str = "capture/dist/record.js";
const SIDECAR_SRC: &str = "capture/src";

/// Exit codes from `capture/src/browser.ts` that callers act on.
const EXIT_NO_HIGHLIGHTS: i32 = 3;
const EXIT_SOFTWARE_RENDERING: i32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("the capture sidecar exited {code}: {stderr}")]
    SidecarFailed { code: i32, stderr: String },
    #[error(
        "no display available: Matterport is WebGL and headless Chromium falls back to \
         SwiftShader, which produces unusable footage. Set DISPLAY to a display with a GPU."
    )]
    NoDisplay,
    #[error(
        "the browser is drawing without the graphics card, so the footage would stutter. \
         Nothing was filmed: {0}"
    )]
    SoftwareRendering(String),
    #[error(
        "this tour has no highlight reel to follow, and a video made for publishing does not \
         guess a route. Its owner can add one in Matterport"
    )]
    NoHighlights,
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

/// Where the camera goes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Route {
    /// The stops the tour's owner chose, at the speed they set. `only` keeps
    /// some of them, counting from 1; empty keeps all.
    Highlights {
        only: Vec<u32>,
    },
    Beats {
        beats: Vec<Beat>,
    },
    Views {
        views: Vec<View>,
    },
}

/// One slow pan from one of the tour's camera positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Names the clip.
    pub name: String,
    /// The position's number as `ss` gives it in a link to the tour, from 1.
    pub position: u32,
    /// Where the pan starts and ends, in degrees turned right from the top of
    /// the floor plan.
    pub from: f32,
    pub to: f32,
    /// Degrees above level.
    #[serde(default)]
    pub tilt: f32,
    pub seconds: f32,
}

/// Views chosen by hand for one tour, to film rooms its highlights leave out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewList {
    pub model_id: String,
    pub views: Vec<View>,
}

impl ViewList {
    /// Why these views cannot be filmed on `model`, if they cannot. Positions
    /// are numbered within one tour and mean nothing in another.
    pub fn check(&self, model: &ModelId) -> Result<(), String> {
        if self.model_id != model.as_str() {
            return Err(format!(
                "the views are for tour {}, not {model}",
                self.model_id
            ));
        }
        if self.views.is_empty() {
            return Err("there are no views to film".to_owned());
        }
        for view in &self.views {
            let name = &view.name;
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!(
                    "view name `{name}` may only use letters, digits, `-` and `_`"
                ));
            }
            if view.position == 0 {
                return Err(format!("{name}: positions count from 1"));
            }
            // Written so that a missing number, NaN, fails too.
            if !(view.seconds > 0.0 && view.seconds <= 60.0) {
                return Err(format!("{name}: seconds must be above 0 and at most 60"));
            }
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct CaptureRequest<'a> {
    url: String,
    width: u32,
    height: u32,
    out_dir: &'a Utf8Path,
    route: Route,
}

#[derive(Debug, Deserialize)]
pub struct CaptureResult {
    pub video_path: Utf8PathBuf,
    pub duration_seconds: f32,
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
    /// The built-in path, for previews of tours with no highlights: about 40
    /// seconds. The voiceover and captions in `assets/` are timed against it.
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
fn check_sidecar_fresh(src_dir: &Path, dist: &Path) -> Result<(), CaptureError> {
    let modified = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let newest = std::fs::read_dir(src_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| modified(&entry.path()))
        .max();
    match (newest, modified(dist)) {
        (Some(src), Some(dist)) if src > dist => Err(CaptureError::SidecarStale),
        _ => Ok(()),
    }
}

/// Name the failures callers act on; the rest keep their output.
fn sidecar_failure(code: i32, stderr: String) -> CaptureError {
    match code {
        EXIT_NO_HIGHLIGHTS => CaptureError::NoHighlights,
        EXIT_SOFTWARE_RENDERING => CaptureError::SoftwareRendering(stderr.trim().to_owned()),
        _ => CaptureError::SidecarFailed { code, stderr },
    }
}

/// Follow the owner's highlights. A tour without any gets the built-in route
/// only if `may_guess`, which must not be set for a cut that can be published.
pub async fn capture_highlights(
    id: &ModelId,
    aspect: Aspect,
    only: Vec<u32>,
    may_guess: bool,
    out_dir: &Utf8Path,
) -> Result<CaptureResult, CaptureError> {
    match capture(id, aspect, Route::Highlights { only }, out_dir).await {
        Err(CaptureError::NoHighlights) if may_guess => {
            tracing::warn!("no highlights on this tour; using the unchecked built-in route");
            let beats = CameraPath::unverified_default().beats;
            capture(id, aspect, Route::Beats { beats }, out_dir).await
        }
        result => result,
    }
}

/// Film the given tour. Takes minutes and needs a display with a GPU behind it.
pub async fn capture(
    id: &ModelId,
    aspect: Aspect,
    route: Route,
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
        route,
    };
    tracing::info!(url = %request.url, "starting capture");

    let output = Command::new("node")
        .args([SIDECAR, "--request", &serde_json::to_string(&request)?])
        .output()
        .await?;
    if !output.status.success() {
        return Err(sidecar_failure(
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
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
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let touch = |name: &str, age: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
            path
        };
        touch("src/record.ts", 60);
        touch("src/clock.ts", 30);
        let (older, newer) = (touch("older.js", 45), touch("newer.js", 0));

        // Any one source file newer than the build is enough.
        assert!(matches!(
            check_sidecar_fresh(&src, &older),
            Err(CaptureError::SidecarStale)
        ));
        assert!(check_sidecar_fresh(&src, &newer).is_ok());
        assert!(check_sidecar_fresh(&dir.join("absent"), &newer).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sidecar_result_line_deserializes() {
        // The exact shape record.ts prints on its last stdout line.
        let line = r#"{"video_path":"out/capture/x.mp4","duration_seconds":39.9}"#;
        let result: CaptureResult = serde_json::from_str(line).unwrap();
        assert_eq!(result.video_path, "out/capture/x.mp4");
    }

    #[test]
    fn routes_serialize_as_the_sidecar_reads_them() {
        let json = |route| serde_json::to_string(&route).unwrap();
        assert_eq!(
            json(Route::Highlights { only: vec![1, 3] }),
            r#"{"kind":"highlights","only":[1,3]}"#
        );
        assert_eq!(
            json(Route::Beats {
                beats: vec![hold(2.0)]
            }),
            r#"{"kind":"beats","beats":[{"kind":"hold","seconds":2.0}]}"#
        );
    }

    fn views(model_id: &str) -> ViewList {
        serde_json::from_str(&format!(
            r#"{{"model_id":"{model_id}","views":[
                {{"name":"pantry","position":40,"from":72,"to":96,"seconds":3}}]}}"#
        ))
        .unwrap()
    }

    #[test]
    fn views_serialize_as_the_sidecar_reads_them() {
        let route = Route::Views {
            views: views("TpHDzFKGCGi").views,
        };
        assert_eq!(
            serde_json::to_string(&route).unwrap(),
            r#"{"kind":"views","views":[{"name":"pantry","position":40,"from":72.0,"to":96.0,"tilt":0.0,"seconds":3.0}]}"#
        );
    }

    #[test]
    fn views_are_refused_on_another_tour_or_if_they_cannot_be_filmed() {
        let model = ModelId::new("TpHDzFKGCGi").unwrap();
        assert_eq!(views("TpHDzFKGCGi").check(&model), Ok(()));
        assert!(views("SxQL3iGyoDo").check(&model).is_err());

        let broken = |change: fn(&mut View)| {
            let mut list = views("TpHDzFKGCGi");
            change(&mut list.views[0]);
            list.check(&model).is_err()
        };
        assert!(broken(|v| v.position = 0));
        assert!(broken(|v| v.seconds = 0.0));
        assert!(broken(|v| v.seconds = f32::NAN));
        // The name becomes a file name.
        assert!(broken(|v| v.name = "../pantry".to_owned()));
        assert!(broken(|v| v.name.clear()));

        let mut none = views("TpHDzFKGCGi");
        none.views.clear();
        assert!(none.check(&model).is_err());
    }

    #[test]
    fn the_sidecars_refusals_are_told_apart_from_its_crashes() {
        let failure = |code| sidecar_failure(code, "why".to_owned());
        assert!(matches!(failure(3), CaptureError::NoHighlights));
        assert!(matches!(failure(4), CaptureError::SoftwareRendering(why) if why == "why"));
        assert!(matches!(
            failure(1),
            CaptureError::SidecarFailed { code: 1, .. }
        ));
    }
}
