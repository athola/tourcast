//! Assembles footage, end card, voiceover, and burned-in captions into a
//! finished social cut. Thin orchestration over ffmpeg.

use camino::{Utf8Path, Utf8PathBuf};
use tokio::process::Command;
use tourcast_core::Aspect;

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("ffmpeg exited {code}: {stderr}")]
    Ffmpeg { code: i32, stderr: String },
    #[error("ffmpeg not found on PATH")]
    NotInstalled,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct AssembleRequest {
    pub footage: Utf8PathBuf,
    pub end_card: Utf8PathBuf,
    pub end_card_seconds: f32,
    pub voiceover: Option<Utf8PathBuf>,
    pub captions: Option<Utf8PathBuf>,
    pub aspect: Aspect,
    /// Seconds to trim off the head, to drop the loading frames.
    pub trim_head_seconds: f32,
    /// Burn a preview watermark across the cut.
    ///
    /// Driven by the job's rights attestation, not by an operator preference.
    /// A publicly viewable Matterport tour is not licensed for commercial
    /// republication, so a cut produced without rights is marked here — at the
    /// video layer, which is what actually gets uploaded.
    pub watermark: bool,
}

/// Build the `-filter_complex` chain and the label carrying the final video.
///
/// Split out from [`assemble`] so it can be tested: ffmpeg is not available in
/// CI, so the filter string is the only part of this crate that can be checked
/// automatically.
fn build_filters(req: &AssembleRequest) -> (Vec<String>, String) {
    let (w, h) = req.aspect.dimensions();

    let mut filters = vec![format!(
        "[0:v]trim=start={t},setpts=PTS-STARTPTS,scale={w}:{h}:force_original_aspect_ratio=increase,\
         crop={w}:{h},fps=30[main]",
        t = req.trim_head_seconds
    )];
    filters.push(format!(
        "[1:v]scale={w}:{h},loop=loop=-1:size=1:start=0,trim=duration={d},fps=30[tail]",
        d = req.end_card_seconds
    ));
    filters.push("[main][tail]concat=n=2:v=1:a=0[v]".to_owned());

    let mut label = "[v]".to_owned();

    // Captions are burned in rather than muxed as a soft track: every social
    // platform autoplays muted, and soft subs do not survive re-encoding on
    // upload.
    if let Some(srt) = &req.captions {
        filters.push(format!(
            "{label}subtitles={srt}:force_style='FontName=DejaVu Sans,FontSize=22,\
             PrimaryColour=&H00FFFFFF,BorderStyle=3,Outline=1'[vsub]"
        ));
        label = "[vsub]".to_owned();
    }

    // Applied last so it sits over the captions and the end card too. Sized
    // relative to frame width so it stays legible in every aspect.
    if req.watermark {
        filters.push(format!(
            "{label}drawtext=font='DejaVu Sans':text='PREVIEW — NOT LICENSED FOR PUBLICATION':\
             fontcolor=white@0.55:fontsize=w/28:x=(w-text_w)/2:y=(h-text_h)/2:\
             box=1:boxcolor=black@0.25:boxborderw=12[vmark]"
        ));
        label = "[vmark]".to_owned();
    }

    (filters, label)
}

pub async fn assemble(req: &AssembleRequest, out: &Utf8Path) -> Result<Utf8PathBuf, VideoError> {
    let (filters, video_label) = build_filters(req);

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-y")
        .arg("-i")
        .arg(req.footage.as_str())
        .arg("-loop")
        .arg("1")
        .arg("-i")
        .arg(req.end_card.as_str());

    if let Some(vo) = &req.voiceover {
        cmd.arg("-i").arg(vo.as_str());
    }

    cmd.arg("-filter_complex")
        .arg(filters.join(";"))
        .arg("-map")
        .arg(&video_label);

    if req.voiceover.is_some() {
        cmd.arg("-map")
            .arg("2:a")
            .arg("-c:a")
            .arg("aac")
            .arg("-b:a")
            .arg("192k")
            .arg("-shortest");
    }

    cmd.arg("-c:v")
        .arg("libx264")
        .arg("-crf")
        .arg("18")
        .arg("-preset")
        .arg("slow")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-movflags")
        .arg("+faststart")
        .arg(out.as_str());

    let output = cmd.output().await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            VideoError::NotInstalled
        } else {
            VideoError::Io(e)
        }
    })?;

    if !output.status.success() {
        return Err(VideoError::Ffmpeg {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(out.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> AssembleRequest {
        AssembleRequest {
            footage: "in.mp4".into(),
            end_card: "card.png".into(),
            end_card_seconds: 6.0,
            voiceover: None,
            captions: None,
            aspect: Aspect::Vertical,
            trim_head_seconds: 2.0,
            watermark: false,
        }
    }

    #[test]
    fn a_plain_cut_ends_on_the_concat_label() {
        let (_, label) = build_filters(&req());
        assert_eq!(label, "[v]");
    }

    #[test]
    fn captions_are_burned_in_and_relabelled() {
        let r = AssembleRequest {
            captions: Some("subs.srt".into()),
            ..req()
        };
        let (filters, label) = build_filters(&r);
        assert_eq!(label, "[vsub]");
        assert!(filters.iter().any(|f| f.contains("subtitles=subs.srt")));
    }

    #[test]
    fn a_preview_cut_is_watermarked() {
        let r = AssembleRequest {
            watermark: true,
            ..req()
        };
        let (filters, label) = build_filters(&r);
        assert_eq!(label, "[vmark]");
        assert!(
            filters
                .iter()
                .any(|f| f.contains("NOT LICENSED FOR PUBLICATION"))
        );
    }

    #[test]
    fn the_watermark_sits_above_the_captions() {
        // Order matters: a watermark under burned-in captions can be
        // obscured, which defeats the point of marking the cut.
        let r = AssembleRequest {
            captions: Some("subs.srt".into()),
            watermark: true,
            ..req()
        };
        let (filters, _) = build_filters(&r);
        let subs = filters
            .iter()
            .position(|f| f.contains("subtitles="))
            .unwrap();
        let mark = filters.iter().position(|f| f.contains("drawtext")).unwrap();
        assert!(mark > subs);
    }

    #[test]
    fn the_watermark_chains_onto_the_caption_label() {
        let r = AssembleRequest {
            captions: Some("subs.srt".into()),
            watermark: true,
            ..req()
        };
        let (filters, _) = build_filters(&r);
        assert!(filters.iter().any(|f| f.starts_with("[vsub]drawtext")));
    }

    #[test]
    fn the_cut_is_scaled_to_the_requested_aspect() {
        let r = AssembleRequest {
            aspect: Aspect::Square,
            ..req()
        };
        let (filters, _) = build_filters(&r);
        assert!(filters[0].contains("crop=1080:1080"), "got {}", filters[0]);
    }
}
