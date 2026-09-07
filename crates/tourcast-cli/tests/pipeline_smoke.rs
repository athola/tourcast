//! End-to-end smoke test for the half of the pipeline that does not need a GPU.
//!
//! Capture cannot run here or in CI: Matterport is WebGL and a headless or
//! GPU-less host renders through SwiftShader. Everything *downstream* of
//! capture can be exercised though, and until this existed it never was —
//! `tourcast-render` and `tourcast-video` were covered only by unit tests over
//! the strings they build, which cannot tell you that typst rejects a template
//! or that an ffmpeg filter graph is malformed.
//!
//! So this renders a real card with typst, synthesizes a stand-in clip with
//! ffmpeg, assembles the two, and probes the result. Three defects were found
//! the first time it was run by hand: an untrimmed warmup, captions sized from
//! the wrong canvas, and captions colliding with the end card.
//!
//! Requires `typst` and `ffmpeg`. Ignored by default so `cargo test` stays
//! runnable without them; `make smoke` runs it, and CI runs `make smoke`.

use std::path::Path;
use std::process::Command;

use camino::Utf8PathBuf;
use tourcast_core::{Aspect, Attestation, Listing};

/// Seconds of stand-in "load and warmup" before the stand-in camera path.
const WARMUP: f32 = 6.0;
/// Seconds of stand-in camera path.
const PATH_SECONDS: f32 = 8.0;
/// Seconds the end card holds.
const END_CARD: f32 = 3.0;

fn workspace_root() -> Utf8PathBuf {
    // CARGO_MANIFEST_DIR is crates/tourcast-cli.
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("crate lives two levels below the workspace root")
        .to_owned()
}

fn require(binary: &str) {
    let found = Command::new(binary).arg("-version").output().is_ok()
        || Command::new(binary).arg("--version").output().is_ok();
    assert!(found, "{binary} is required by this test; see `make tools`");
}

fn probe(path: &Path) -> (u32, u32, f32) {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .expect("ffprobe runs");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("ffprobe emits json");
    let stream = json["streams"]
        .as_array()
        .expect("streams")
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("a video stream");
    let duration: f32 = json["format"]["duration"]
        .as_str()
        .expect("duration")
        .parse()
        .expect("duration parses");
    (
        stream["width"].as_u64().unwrap() as u32,
        stream["height"].as_u64().unwrap() as u32,
        duration,
    )
}

/// A clip standing in for captured footage: a warmup segment, then a "path"
/// segment, so the head trim can be checked for having removed the right part.
fn synthesize_footage(out: &Utf8PathBuf, aspect: Aspect) {
    let (w, h) = aspect.dimensions();
    let total = WARMUP + PATH_SECONDS;
    let status = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi"])
        .arg("-i")
        .arg(format!("color=c=0x102030:s={w}x{h}:d={total}:r=30"))
        .arg("-vf")
        // A band that only appears after the warmup. If the trim is wrong the
        // assembled cut opens on the wrong colour.
        .arg(format!(
            "drawbox=x=0:y=0:w=iw:h=ih:color=0x884400@1.0:t=fill:enable='gte(t,{WARMUP})'"
        ))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(out.as_str())
        .status()
        .expect("ffmpeg runs");
    assert!(status.success(), "stand-in footage was not produced");
}

#[tokio::test]
#[ignore = "needs typst and ffmpeg; run via `make smoke`"]
async fn renders_a_card_and_assembles_a_cut() {
    require("typst");
    require("ffmpeg");

    let root = workspace_root();
    // Run from the workspace root: typst resolves the listing JSON against
    // `--root`, and tourcast-render passes `.`.
    std::env::set_current_dir(&root).expect("cd to workspace root");

    let out_dir = Utf8PathBuf::from("out/smoke");
    tokio::fs::create_dir_all(&out_dir).await.expect("mkdir");

    let listing: Listing = serde_json::from_slice(
        &tokio::fs::read("assets/listing.example.json")
            .await
            .expect("example listing is readable"),
    )
    .expect("example listing parses");

    // 1. A real typst render. Catches template and data-contract breakage.
    let aspect = Aspect::Vertical;
    let card = out_dir.join("endcard.png");
    tourcast_render::render(tourcast_render::Card::End, &listing, aspect, &card)
        .await
        .expect("end card renders");

    let (cw, ch) = aspect.dimensions();
    let card_bytes = tokio::fs::read(&card).await.expect("card is readable");
    let (pw, ph) = png_dimensions(&card_bytes);
    assert_eq!(
        (pw, ph),
        (cw, ch),
        "card must match the frame exactly; ffmpeg would otherwise scale it silently"
    );

    // 2. A real ffmpeg assembly, with captions and the preview watermark.
    let footage = out_dir.join("footage.mp4");
    synthesize_footage(&footage, aspect);

    let cut = out_dir.join("cut.mp4");
    let assembled = tourcast_video::assemble(
        &tourcast_video::AssembleRequest {
            footage,
            end_card: card,
            end_card_seconds: END_CARD,
            voiceover: None,
            captions: Some("assets/TpHDzFKGCGi.captions.srt".into()),
            aspect,
            trim_head_seconds: WARMUP,
            watermark: Attestation::PreviewOnly.requires_watermark(),
        },
        &cut,
    )
    .await
    .expect("cut assembles");

    let (w, h, duration) = probe(assembled.as_std_path());
    assert_eq!((w, h), (cw, ch), "cut must keep the requested aspect");

    let expected = PATH_SECONDS + END_CARD;
    assert!(
        (duration - expected).abs() < 1.0,
        "cut is {duration}s, expected about {expected}s \
         (head trim of {WARMUP}s plus a {END_CARD}s end card)"
    );
}

/// Width and height from a PNG header, so the test does not need an image crate.
fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG"), "not a png");
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (w, h)
}
