//! Assembles walkthrough footage and card overlays into a finished video.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use thiserror::Error;
use tokio::process::Command;
use tourcast_core::CardSpec;

/// One card overlay, already rendered to a PNG.
#[derive(Debug, Clone)]
pub struct Overlay {
    /// The rendered PNG.
    pub image: PathBuf,
    /// When it appears, in milliseconds.
    pub at_ms: u64,
    /// When it disappears, in milliseconds.
    pub until_ms: u64,
}

impl Overlay {
    /// Pair a rendered image with the timing from its spec.
    pub fn from_spec(spec: &CardSpec, image: PathBuf) -> Self {
        Self {
            image,
            at_ms: spec.at_ms,
            until_ms: spec.end_ms(),
        }
    }
}

/// Why assembly failed.
#[derive(Debug, Error)]
pub enum RenderError {
    /// The captured footage is missing.
    #[error("captured footage not found at `{0}`")]
    FootageMissing(PathBuf),

    /// ffmpeg is not installed or not on PATH.
    #[error("could not run ffmpeg (`{binary}`): {source}")]
    FfmpegUnavailable {
        /// The binary we tried to run.
        binary: String,
        /// Underlying spawn error.
        #[source]
        source: std::io::Error,
    },

    /// ffmpeg ran and failed.
    #[error("ffmpeg exited with status {status}: {stderr}")]
    FfmpegFailed {
        /// Exit status.
        status: String,
        /// ffmpeg's diagnostics, tail only.
        stderr: String,
    },

    /// Creating the output directory failed.
    #[error("i/o error assembling video: {0}")]
    Io(#[from] std::io::Error),
}

/// Assembles the final video.
#[derive(Debug, Clone)]
pub struct Assembler {
    ffmpeg_bin: PathBuf,
}

impl Default for Assembler {
    fn default() -> Self {
        Self {
            ffmpeg_bin: PathBuf::from("ffmpeg"),
        }
    }
}

impl Assembler {
    /// Use a specific ffmpeg binary.
    pub fn with_binary(ffmpeg_bin: impl Into<PathBuf>) -> Self {
        Self {
            ffmpeg_bin: ffmpeg_bin.into(),
        }
    }

    /// Overlay `cards` onto `footage` and write the result to `output`.
    pub async fn assemble(
        &self,
        footage: &Path,
        overlays: &[Overlay],
        output: &Path,
    ) -> Result<PathBuf, RenderError> {
        if !footage.exists() {
            return Err(RenderError::FootageMissing(footage.to_path_buf()));
        }
        if let Some(parent) = output.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let mut command = Command::new(&self.ffmpeg_bin);
        command.arg("-y").arg("-i").arg(footage);
        for overlay in overlays {
            command.arg("-i").arg(&overlay.image);
        }

        let filter = build_filter_graph(overlays);
        if !filter.is_empty() {
            command.arg("-filter_complex").arg(&filter);
            command.arg("-map").arg(format!("[v{}]", overlays.len()));
        }

        command
            .arg("-c:v")
            .arg("libx264")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg("-movflags")
            .arg("+faststart")
            .arg(output);

        let result = command
            .output()
            .await
            .map_err(|source| RenderError::FfmpegUnavailable {
                binary: self.ffmpeg_bin.display().to_string(),
                source,
            })?;

        if !result.status.success() {
            let stderr = String::from_utf8_lossy(&result.stderr);
            return Err(RenderError::FfmpegFailed {
                status: result.status.to_string(),
                // ffmpeg is extremely chatty; the tail carries the actual error.
                stderr: tail(&stderr, 40),
            });
        }

        Ok(output.to_path_buf())
    }
}

/// Build the `-filter_complex` chain that layers each card over the footage.
///
/// Each overlay is enabled only between its start and end time, so the cards
/// appear and disappear on the schedule the [`CardSpec`] describes.
fn build_filter_graph(overlays: &[Overlay]) -> String {
    if overlays.is_empty() {
        return String::new();
    }

    let mut steps = Vec::with_capacity(overlays.len());
    for (index, overlay) in overlays.iter().enumerate() {
        let previous = if index == 0 {
            "[0:v]".to_owned()
        } else {
            format!("[v{index}]")
        };
        let start = overlay.at_ms as f64 / 1000.0;
        let end = overlay.until_ms as f64 / 1000.0;
        steps.push(format!(
            "{previous}[{input}:v]overlay=0:0:enable='between(t,{start:.3},{end:.3})'[v{next}]",
            input = index + 1,
            next = index + 1,
        ));
    }
    steps.join(";")
}

fn tail(text: &str, lines: usize) -> String {
    let collected: Vec<&str> = text.lines().collect();
    let start = collected.len().saturating_sub(lines);
    collected[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tourcast_core::CardKind;

    fn overlay(at_ms: u64, until_ms: u64) -> Overlay {
        Overlay {
            image: PathBuf::from("card.png"),
            at_ms,
            until_ms,
        }
    }

    #[test]
    fn empty_overlays_produce_no_filter() {
        assert!(build_filter_graph(&[]).is_empty());
    }

    #[test]
    fn first_overlay_reads_from_the_footage_stream() {
        let filter = build_filter_graph(&[overlay(0, 3_000)]);
        assert!(filter.starts_with("[0:v][1:v]overlay"), "got {filter}");
    }

    #[test]
    fn overlays_chain_through_intermediate_labels() {
        let filter = build_filter_graph(&[overlay(0, 3_000), overlay(4_000, 7_000)]);
        assert!(filter.contains("[v1]"), "second step consumes the first");
        assert!(filter.ends_with("[v2]"), "got {filter}");
    }

    #[test]
    fn timings_are_converted_to_seconds() {
        let filter = build_filter_graph(&[overlay(1_500, 4_250)]);
        assert!(filter.contains("between(t,1.500,4.250)"), "got {filter}");
    }

    #[test]
    fn overlay_timing_comes_from_the_card_spec() {
        let spec = CardSpec {
            kind: CardKind::Stat,
            headline: "h".to_owned(),
            subhead: None,
            at_ms: 2_000,
            duration_ms: 1_500,
        };
        let overlay = Overlay::from_spec(&spec, PathBuf::from("c.png"));
        assert_eq!(overlay.at_ms, 2_000);
        assert_eq!(overlay.until_ms, 3_500);
    }

    #[tokio::test]
    async fn missing_footage_is_reported_before_ffmpeg_runs() {
        let assembler = Assembler::with_binary("definitely-not-ffmpeg");
        let err = assembler
            .assemble(
                Path::new("no/such/footage.mp4"),
                &[],
                Path::new("/tmp/o.mp4"),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, RenderError::FootageMissing(_)));
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\nb\nc\nd", 2), "c\nd");
        assert_eq!(tail("a", 5), "a");
    }
}
