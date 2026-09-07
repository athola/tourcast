---
name: typst-cards
description: Working on Typst card templates in cards/templates/ or the tourcast-cards crate — card layout, overlay geometry, watermarking, typst CLI invocation. Use before editing .typ files or crates/tourcast-cards.
---

# Typst cards

Cards are transparent PNG overlays composited onto the walkthrough footage by
ffmpeg. They are rendered by invoking the `typst` CLI as a subprocess rather
than linking a library, so template edits do not need a Rust rebuild.

## Geometry — do not change one number in isolation

| Thing | Value | Where |
| --- | --- | --- |
| Page | 540pt x 960pt | `cards/templates/common.typ` |
| Render density | 144 ppi | `--ppi` in `crates/tourcast-cards/src/lib.rs` |
| Result | 1080 x 1920 px | matches `CaptureRequest::social` |

540pt at 144ppi is exactly 1080px. The 2x over the video's pixel dimensions is
deliberate: it supersamples text so it stays crisp over moving footage.

Change the page size **and** the ppi together, or ffmpeg will silently scale
your overlays and you will get soft text with no error anywhere.

Backgrounds must stay `fill: none`. A card with an opaque page covers the video.

## Passing data in

Values arrive as CLI inputs and are read through the `input` helper:

```typst
#let input(key) = sys.inputs.at(key, default: "")
```

The Rust side passes `headline`, `subhead` and `watermark`. `--input` values are
always strings, so `watermark` is `"1"` / `"0"`, not a boolean. Always supply a
default — a missing input is a hard Typst error, and it surfaces as a failed job
minutes into a pipeline.

## The watermark is a product requirement

A publicly viewable Matterport tour is **not** licensed for commercial
republication. `Attestation::PreviewOnly` — the default — sets
`requires_watermark()`, which drives `watermark()` in `common.typ`.

Do not make it subtle, small, or easy to disable. Its job is to stop an
unlicensed cut being mistaken for a publishable one after it leaves the
pipeline. If you are tempted to tone it down, the change you actually want is a
proper rights attestation on the job.

## Adding a card kind

1. Add a variant to `CardKind` in `crates/tourcast-core/src/card.rs`.
2. Map it to a filename in `CardKind::template`.
3. Create `cards/templates/<name>.typ`, starting with
   `#import "common.typ": *` and `#show: setup`.
4. End it with `#watermark()`. The existing test that every kind maps to a
   `.typ` file will cover the mapping; nothing checks the file exists at compile
   time, so verify by rendering.

## Verifying

`typst` is not in CI, so template errors will not be caught by `make check`.
Render by hand:

```sh
typst compile --format png --ppi 144 \
  --input headline="4 bed / 2 bath" \
  --input subhead="Downtown" \
  --input watermark=1 \
  cards/templates/title.typ /tmp/title.png
```

Check the output is 1080x1920 and has an alpha channel.
