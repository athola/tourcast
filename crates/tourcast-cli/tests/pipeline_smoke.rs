//! Everything after capture, against real typst and ffmpeg.
//!
//! Ignored by default so `cargo test` runs without those binaries. `make smoke`
//! runs it, in CI too.

use std::process::Command;

use camino::Utf8Path;
use tourcast_core::{Aspect, Listing};
use tourcast_render::Card;
use tourcast_video::AssembleRequest;

/// Seconds of stand-in warmup, then of stand-in camera path.
const WARMUP: f32 = 6.0;
const PATH_SECONDS: f32 = 8.0;
const END_CARD: f32 = 3.0;

/// Run from the workspace root, as the templates' paths expect.
fn setup() -> (Listing, &'static Utf8Path) {
    std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    let out_dir = Utf8Path::new("out/smoke");
    std::fs::create_dir_all(out_dir).unwrap();
    let listing = std::fs::read("assets/listing.example.json").unwrap();
    (serde_json::from_slice(&listing).unwrap(), out_dir)
}

fn run(command: &mut Command) -> Vec<u8> {
    let output = command.output().expect("run `make tools` first");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Width, height and duration of a video.
fn probe(path: &Utf8Path) -> (u32, u32, f32) {
    let out = run(Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-of", "json"])
        .args(["-show_entries", "stream=width,height:format=duration"])
        .arg(path));
    let json: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let stream = &json["streams"][0];
    let duration = json["format"]["duration"].as_str().unwrap();
    (
        stream["width"].as_u64().unwrap() as u32,
        stream["height"].as_u64().unwrap() as u32,
        duration.parse().unwrap(),
    )
}

/// The first frame as raw RGB.
fn first_frame(path: &Utf8Path) -> Vec<u8> {
    run(Command::new("ffmpeg")
        .args(["-v", "error", "-i", path.as_str(), "-frames:v", "1"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"]))
}

fn png_dimensions(path: &Utf8Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"), "not a png");
    let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

/// A clip that is blue for the warmup and orange for the camera path, so a cut
/// shows whether the right part was trimmed.
fn synthesize_footage(out: &Utf8Path, aspect: Aspect) {
    let (w, h) = aspect.dimensions();
    let total = WARMUP + PATH_SECONDS;
    run(Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg(format!("color=c=0x102030:s={w}x{h}:d={total}:r=30"))
        .arg("-vf")
        .arg(format!(
            "drawbox=w=iw:h=ih:color=0x884400:t=fill:enable='gte(t,{WARMUP})'"
        ))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(out));
}

#[tokio::test]
#[ignore = "needs typst and ffmpeg; run via `make smoke`"]
async fn assembles_a_marked_cut_with_and_without_an_end_card() {
    let (listing, out_dir) = setup();
    let aspect = Aspect::Vertical;
    let footage = out_dir.join("footage.mp4");
    synthesize_footage(&footage, aspect);

    let card = out_dir.join("endcard.png");
    tourcast_render::render(Card::End, &listing, aspect, &card)
        .await
        .unwrap();
    assert_eq!(
        png_dimensions(&card),
        aspect.dimensions(),
        "ffmpeg would scale a mismatched card without complaint"
    );

    for (end_card, seconds) in [(Some(card), PATH_SECONDS + END_CARD), (None, PATH_SECONDS)] {
        let cut = out_dir.join("cut.mp4");
        tourcast_video::assemble(
            &AssembleRequest {
                footage: footage.clone(),
                end_card,
                end_card_seconds: END_CARD,
                voiceover: None,
                captions: Some("assets/TpHDzFKGCGi.captions.srt".into()),
                aspect,
                trim_head_seconds: WARMUP,
                watermark: true,
            },
            &cut,
        )
        .await
        .unwrap();

        let (w, h, duration) = probe(&cut);
        assert_eq!((w, h), aspect.dimensions());
        assert!(
            (duration - seconds).abs() < 0.5,
            "cut is {duration}s, expected {seconds}s"
        );

        let pixels = first_frame(&cut);
        assert!(pixels[0] > pixels[2], "the cut opens on the warmup");
        // The watermark is the only thing across the middle of the first frame.
        let row = &pixels[(h / 2 * w * 3) as usize..][..(w * 3) as usize];
        let light = row.chunks(3).filter(|p| p[2] > 100).count();
        assert!(light > 20, "no watermark on the cut ({light} light pixels)");
    }
}

/// A long value has no break opportunity, so Typst runs it off the card, or
/// wraps the line it shares, without an error. Only the pixels show it.
#[tokio::test]
#[ignore = "needs typst and ffmpeg; run via `make smoke`"]
async fn business_card_text_fits() {
    /// 0.25in at 300ppi, less a little for glyph side bearing.
    const SAFE_PX: u32 = 75 - 9;
    /// The masthead bleeds to the edge deliberately; look below it.
    const BELOW_BAND_PX: u32 = 200;
    /// One 6.5pt line is about 27px tall.
    const ONE_LINE_MAX_PX: usize = 40;

    let (listing, out_dir) = setup();
    let card = out_dir.join("business-card.png");
    tourcast_render::render(Card::Business, &listing, Aspect::Landscape, &card)
        .await
        .unwrap();

    let (w, h) = png_dimensions(&card);
    let rgb = first_frame(&card);
    let inked = |x: u32, y: u32| {
        let i = ((y * w + x) * 3) as usize;
        rgb[i..i + 3].iter().map(|&c| u32::from(c)).sum::<u32>() < 600
    };

    for y in BELOW_BAND_PX..h {
        for x in (0..SAFE_PX).chain(w - SAFE_PX..w) {
            assert!(
                !inked(x, y),
                "text reaches ({x}, {y}), outside the safe area"
            );
        }
    }

    // The block has no leading, so a wrapped last line shows as one taller band.
    let last_line = (BELOW_BAND_PX..h)
        .rev()
        .map(|y| (SAFE_PX..w - SAFE_PX).any(|x| inked(x, y)))
        .skip_while(|inked| !inked)
        .take_while(|inked| *inked)
        .count();
    assert!(
        (1..=ONE_LINE_MAX_PX).contains(&last_line),
        "the address and website no longer share a line: it is {last_line}px tall"
    );
}
