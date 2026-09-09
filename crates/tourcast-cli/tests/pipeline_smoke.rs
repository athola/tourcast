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

/// Decode a PNG to raw RGB by piping it through ffmpeg.
///
/// ffmpeg is already required by this file, so this avoids pulling an image
/// crate in just to look at a few margin pixels.
fn decode_rgb(path: &Utf8PathBuf) -> (u32, u32, Vec<u8>) {
    let bytes = std::fs::read(path.as_std_path()).expect("card is readable");
    let (w, h) = png_dimensions(&bytes);
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path.as_str())
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("ffmpeg decodes the card");
    assert!(
        out.stdout.len() as u32 >= w * h * 3,
        "ffmpeg returned {} bytes for a {w}x{h} image",
        out.stdout.len()
    );
    (w, h, out.stdout)
}

/// The business card's text must stay inside the safe area.
///
/// This is the bug class that has cost the most here. A long value -- an
/// email, a URL -- has no break opportunity, so Typst does not wrap it: it
/// runs past its column into whatever sits alongside, or off the card. Three
/// separate drafts shipped a collision that `make typecheck-typst` was
/// completely blind to, because the template compiles perfectly either way.
/// Only the rendered pixels show it.
#[tokio::test]
#[ignore = "needs typst and ffmpeg; run via `make smoke`"]
async fn business_card_text_stays_inside_the_safe_area() {
    require("typst");
    require("ffmpeg");
    std::env::set_current_dir(workspace_root()).expect("cd to workspace root");

    let out = Utf8PathBuf::from("out/smoke/business-card.png");
    tokio::fs::create_dir_all(out.parent().unwrap())
        .await
        .expect("mkdir");

    let listing: Listing = serde_json::from_slice(
        &tokio::fs::read("assets/listing.example.json")
            .await
            .expect("example listing is readable"),
    )
    .expect("example listing parses");

    tourcast_render::render(
        tourcast_render::Card::Business,
        &listing,
        Aspect::Landscape,
        &out,
    )
    .await
    .expect("business card renders");

    let (w, h, rgb) = decode_rgb(&out);

    // 0.125in bleed plus 0.125in inside the trim, at 300ppi.
    const SAFE_PX: u32 = 75;
    // Glyphs overhang their layout box by a fraction of a point of side
    // bearing. That is normal typography, not overflow, and it still leaves
    // about 8pt of clearance from the trim line -- guillotines wander by
    // roughly 4.5pt.
    const TOLERANCE_PX: u32 = 9;
    // The masthead band and its keyline run to the page edge deliberately, so
    // only the area below them is checked.
    const BELOW_BAND_PX: u32 = 200;

    let inked = |x: u32, y: u32| {
        let i = ((y * w + x) * 3) as usize;
        let (r, g, b) = (rgb[i] as u32, rgb[i + 1] as u32, rgb[i + 2] as u32);
        r + g + b < 600
    };

    let limit = SAFE_PX - TOLERANCE_PX;
    let mut worst: Option<(u32, u32)> = None;
    for y in BELOW_BAND_PX..h {
        for x in (0..limit).chain((w - limit)..w) {
            if inked(x, y) {
                worst = Some((x, y));
            }
        }
    }

    assert!(
        worst.is_none(),
        "card text reaches {:?}, outside the {SAFE_PX}px safe area. A long \
         address, email or URL has overflowed: give it a wider cell or its own \
         row rather than shrinking it below about 6.5pt.",
        worst.unwrap()
    );

    // The last line of the card is the address and the website sharing a row.
    // Measured, because the failure is silent in both directions -- in a fixed
    // cell an over-long value overflows its neighbour, and across a break
    // opportunity it quietly wraps instead. The safe-area check above catches
    // the first; this catches the second.
    let mut bands: Vec<(u32, u32)> = Vec::new();
    let mut start: Option<u32> = None;
    for y in BELOW_BAND_PX..h {
        let row_has_ink = (limit..(w - limit)).any(|x| inked(x, y));
        match (row_has_ink, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                bands.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        bands.push((s, h));
    }

    // Every text band below the masthead, not a fixed window. An earlier
    // version scanned from 55% down the card and counted an exact number of
    // lines, which broke the moment the type changed and the job title drifted
    // into the window -- the test failed on a card that was perfectly fine.
    assert!(
        bands.len() >= 3,
        "expected at least the name, phone, email and contact lines below the \
         masthead, found {} text bands",
        bands.len()
    );

    // Height, not count. The block sets `leading: 0`, so a wrapped pair has no
    // blank row between its two lines and merges into a single band: it is
    // twice as tall, not twice as many. One 6.5pt line is about 27px at
    // 300ppi, so two would be past 50.
    const ONE_LINE_MAX_PX: u32 = 40;
    let last = bands.last().copied().expect("checked non-empty above");
    let last_height = last.1 - last.0;
    assert!(
        last_height <= ONE_LINE_MAX_PX,
        "the address and website are no longer on one line: that band is \
         {last_height}px tall, and a single line at this size is about 27px. \
         Together they need roughly 212pt at 6.5pt and the content area is \
         234pt -- reduce their size or shorten a value."
    );
}

/// Width and height from a PNG header, so the test does not need an image crate.
fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG"), "not a png");
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (w, h)
}
