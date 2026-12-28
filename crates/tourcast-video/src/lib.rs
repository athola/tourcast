//! Assembles footage, end card, voiceover and burned-in captions into a
//! finished cut. Thin orchestration over ffmpeg.

mod rotation;
pub mod straighten;

use camino::{Utf8Path, Utf8PathBuf};
use tokio::process::Command;
use tourcast_core::Aspect;

/// How long the end card holds unless told otherwise.
pub const END_CARD_SECONDS: f32 = 6.0;

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("ffmpeg exited {code}: {stderr}")]
    Ffmpeg { code: i32, stderr: String },
    #[error("ffmpeg not found on PATH")]
    NotInstalled,
    #[error("could not straighten: {0}")]
    Straighten(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug)]
pub struct AssembleRequest {
    pub footage: Utf8PathBuf,
    pub end_card: Option<Utf8PathBuf>,
    pub end_card_seconds: f32,
    pub voiceover: Option<Utf8PathBuf>,
    pub captions: Option<Utf8PathBuf>,
    pub aspect: Aspect,
    /// Seconds to trim off the head, to drop the loading frames.
    pub trim_head_seconds: f32,
    /// Burn a preview watermark across the cut. Driven by the job's rights
    /// attestation, never by an operator preference.
    pub watermark: bool,
}

/// Caption size in pixels. Keyed off the shorter side, which is 1080 in every
/// aspect, so captions look the same size in every cut.
fn caption_font_size(aspect: Aspect) -> u32 {
    let (w, h) = aspect.dimensions();
    w.min(h) / 22
}

/// Distance from the bottom of the frame to the caption baseline, in pixels.
/// Reels and TikTok cover roughly the bottom 15% with their own controls.
fn caption_bottom_margin(aspect: Aspect) -> u32 {
    let (_, h) = aspect.dimensions();
    let percent = match aspect {
        Aspect::Vertical => 15,
        Aspect::Square => 12,
        Aspect::Landscape => 8,
    };
    h * percent / 100
}

/// The `-filter_complex` chain and the label carrying the final video.
fn build_filters(req: &AssembleRequest) -> (String, &'static str) {
    let (w, h) = req.aspect.dimensions();

    let mut filters = vec![format!(
        "[0:v]trim=start={t},setpts=PTS-STARTPTS,scale={w}:{h}:force_original_aspect_ratio=increase,\
         crop={w}:{h},fps=30[main]",
        t = req.trim_head_seconds
    )];
    let mut label = "[main]";

    if req.end_card.is_some() {
        filters.push(format!(
            "[1:v]scale={w}:{h},loop=loop=-1:size=1:start=0,trim=duration={d},fps=30[tail]",
            d = req.end_card_seconds
        ));
        filters.push("[main][tail]concat=n=2:v=1:a=0[v]".to_owned());
        label = "[v]";
    }

    // Burned in rather than muxed: social platforms autoplay muted and drop
    // soft subtitles on upload. PlayRes is pinned to the frame because
    // `force_style` sizes are in script units; this makes them pixels.
    if let Some(srt) = &req.captions {
        let font = caption_font_size(req.aspect);
        let margin = caption_bottom_margin(req.aspect);
        filters.push(format!(
            "{label}subtitles={srt}:force_style='FontName=DejaVu Sans,FontSize={font},\
             PrimaryColour=&H00FFFFFF,BorderStyle=3,Outline=2,Shadow=0,Alignment=2,\
             MarginV={margin},PlayResX={w},PlayResY={h}'[vsub]"
        ));
        label = "[vsub]";
    }

    // Last, so nothing covers it.
    if req.watermark {
        filters.push(format!(
            "{label}drawtext=font='DejaVu Sans':text='PREVIEW — NOT LICENSED FOR PUBLICATION':\
             fontcolor=white@0.55:fontsize=w/28:x=(w-text_w)/2:y=(h-text_h)/2:\
             box=1:boxcolor=black@0.25:boxborderw=12[vmark]"
        ));
        label = "[vmark]";
    }

    (filters.join(";"), label)
}

pub async fn assemble(req: &AssembleRequest, out: &Utf8Path) -> Result<(), VideoError> {
    let (filters, video) = build_filters(req);

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-i", req.footage.as_str()]);
    if let Some(card) = &req.end_card {
        cmd.args(["-loop", "1", "-i", card.as_str()]);
    }
    if let Some(voiceover) = &req.voiceover {
        cmd.args(["-i", voiceover.as_str()]);
    }

    cmd.args(["-filter_complex", &filters, "-map", video]);
    if req.voiceover.is_some() {
        let audio = if req.end_card.is_some() { "2:a" } else { "1:a" };
        cmd.args(["-map", audio, "-c:a", "aac", "-b:a", "192k", "-shortest"]);
    }
    cmd.args(["-c:v", "libx264", "-crf", "18", "-preset", "slow"])
        .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
        .arg(out);

    let output = cmd.output().await.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => VideoError::NotInstalled,
        _ => e.into(),
    })?;
    if !output.status.success() {
        return Err(VideoError::Ffmpeg {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> AssembleRequest {
        AssembleRequest {
            footage: "in.mp4".into(),
            end_card: Some("card.png".into()),
            end_card_seconds: 6.0,
            voiceover: None,
            captions: None,
            aspect: Aspect::Vertical,
            trim_head_seconds: 2.0,
            watermark: false,
        }
    }

    #[test]
    fn a_plain_cut_is_scaled_and_ends_on_the_concat() {
        let (filters, label) = build_filters(&req());
        assert_eq!(label, "[v]");
        assert!(filters.contains("crop=1080:1920"), "got {filters}");
    }

    #[test]
    fn a_cut_without_an_end_card_is_still_trimmed_and_watermarked() {
        let (filters, label) = build_filters(&AssembleRequest {
            end_card: None,
            watermark: true,
            ..req()
        });
        assert_eq!(label, "[vmark]");
        assert!(filters.starts_with("[0:v]trim=start=2,"), "got {filters}");
        assert!(filters.contains("[main]drawtext"), "got {filters}");
        assert!(!filters.contains("[1:v]"), "got {filters}");
    }

    #[test]
    fn the_watermark_sits_above_captions_pinned_to_the_frame() {
        let (filters, label) = build_filters(&AssembleRequest {
            captions: Some("subs.srt".into()),
            watermark: true,
            ..req()
        });
        assert_eq!(label, "[vmark]");
        assert!(filters.contains("[v]subtitles=subs.srt"), "got {filters}");
        assert!(
            filters.contains("PlayResX=1080,PlayResY=1920"),
            "got {filters}"
        );
        assert!(filters.contains("[vsub]drawtext"), "got {filters}");
    }

    #[test]
    fn captions_are_one_size_and_clear_the_platform_chrome() {
        let sizes = [Aspect::Landscape, Aspect::Vertical, Aspect::Square].map(caption_font_size);
        assert_eq!(sizes, [49; 3]);
        assert_eq!(caption_bottom_margin(Aspect::Vertical), 288);
    }
}
