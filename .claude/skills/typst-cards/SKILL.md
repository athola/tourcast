---
name: typst-cards
description: Use when editing anything under typst/, adding a card template, or changing how tourcast-render invokes the Typst CLI. Covers the data contract, page sizing for pixel-exact output, brand tokens, and print bleed.
---

# Typst cards

## Data contract

`tourcast-render` writes the `Listing` struct to a JSON file and passes its
path as `--input data=<path>`. Templates read it with `listing()` from
`typst/lib/brand.typ`.

`sys.inputs` values are always strings. Convert with `int()` or `float()`
before arithmetic. This is why the listing arrives as a JSON file rather
than as a pile of `--input` flags — numbers stay numbers.

Any field added to `Listing` in `tourcast-core` must be added to every
template that reads it, or Typst fails at compile time with a field access
error. That failure is caught by `make typecheck-typst`.

## Page sizing

Typst pages are physical, not pixel. Output pixel dimensions are page size
times PPI. `ppi_for()` in `tourcast-render` and the page declarations in the
templates must agree, or cards come out the wrong size.

When adding an aspect ratio, update `Aspect::dimensions()`, `ppi_for()`, and
the template's `#set page` together.

## Long values overflow, they do not wrap

An email address, a URL and a phone number have no break opportunity, so Typst
cannot wrap them. Placed in a fixed-width column or positioned absolutely, a
long one silently runs through whatever sits beside it — no warning, no error,
a card that looks fine in the source and is broken in the render.

The business card collided twice this way before it was laid out as a grid
with the email given a full-width row. When you place a value that could be
long:

- put it in a grid cell, never at absolute coordinates beside another value;
- size the *other* column `auto` so the long value gets the remainder;
- if it still does not fit, give it a row of its own rather than shrinking it
  below about 6.5pt, which is the floor for print legibility.

And check the render. `make typecheck-typst` compiles the template; it cannot
see two strings sitting on top of each other.

## Brand tokens

All colour and font values live in `typst/lib/brand.typ`. Never hardcode a
colour in a template. A rebrand should be one edit to that file.

**The palette is Longview Home Center's own.** Sampled on 2026-09-09 from a
screenshot of their site: navy `#345478`, brick red `#A85040`, badge cream
`#F0ECE4`. The navy is the same value as their primary call-to-action button,
so it is the house colour rather than one shade of it. `ink`, `muted` and
`rule` are derived from that navy — the badge has no value doing body-copy
work — and are commented as derived in `brand.typ`.

Two things worth keeping if you resample:

- **Take the dominant solid-fill colour, not the average.** Averaging a
  region drags the result toward grey because it includes every anti-aliased
  edge pixel. Sampling their badge by mean gave `#3A5577`; by mode it gave
  `#345478`, which is the real fill.
- **Their identity is East Texas made literal** — a shield holding a pump jack
  against pines, LONGVIEW in brick over a cream sunburst, HOME CENTER between
  two stars on navy. Navy carries the design and the red is for emphasis only,
  which is how the badge itself uses it. The star separating the address and
  website on the business card is lifted from that mark; a separator taken
  from the client's own logo is the opposite of the generic middle dot it
  replaced.

Their site sets everything but the badge in a bold grotesque, so the cards are
sans throughout. A serif name would be a typeface they do not use anywhere.

## Print vs screen

Business cards render at 3.75in x 2.25in: a 3.5x2 card plus 0.125in bleed
per side. Background art must run to the page edge, text must stay 0.125in
inside the trim line on top of the bleed. Printers trim inconsistently and
text near the edge gets cut.

Screen cards (end card, lower third) have no bleed but do have title-safe
insets. Do not confuse the two.

The lower third renders with `fill: none` for a transparent PNG, then gets
composited in ffmpeg. Do not give it a background.


## The watermark is at the video layer, not the card layer

A publicly viewable Matterport tour is not licensed for commercial
republication, so cuts produced without rights are watermarked. That mark is
applied by `tourcast-video` as an ffmpeg `drawtext` filter over the finished
cut, **not** by these templates.

That placement is deliberate: the cut is what gets uploaded, and a card-level
mark would only cover the seconds the card is on screen. It is driven by
`Attestation::requires_watermark()` on the job, never by an operator
preference.

Do not add a watermark to the Typst templates as well, and do not make the
video one optional.

## Verifying templates

`typst` is installed in CI, so `make typecheck-typst` runs there and catches
templates that fail to compile. That is a weaker check than it sounds: it
proves the template compiles, not that the card is the right size or that
ffmpeg can use it.

`make smoke` is the stronger one. It renders a card for real, asserts its
pixel dimensions match the frame, and assembles it into a cut with real
ffmpeg. CI runs it after `make check`. Run `make tools-report` to confirm you
have both binaries locally.


## Page sizing: pixels, points, and ppi

Typst pages are physical. Rendering happens at `--ppi`, so one output pixel is
`72/ppi` points. `brand.typ` exposes that as `px()`, and every screen card sets
its page with it:

```typst
#set page(width: px(frame-width()), height: px(frame-height()), ...)
```

`frame-width()` and `frame-height()` read the `width` and `height` inputs that
`tourcast-render` passes from `Aspect::dimensions()`.

Two traps here, both of which produce a plausible-looking card rather than an
error:

1. **Pass both dimensions.** `endcard.typ` once derived height from width
   alone. Vertical (1080x1920) and square (1080x1080) share a width, so every
   vertical card rendered as a square, and ffmpeg scaled it without
   complaining.
2. **`px()` and `ppi_for` must agree.** `brand.ppi` and `ppi_for` in
   `crates/tourcast-render/src/lib.rs` describe the same number from two
   sides. Change one and cards come out the wrong size with no error anywhere.

## Density is per card, not per aspect

`ppi_for` keys off `Card`, not `Aspect`:

- `End` and `LowerThird` are screen artifacts sized to video frames — 96 ppi.
- `Business` is a print artifact, 3.5x2in with bleed — 300 ppi. At 96 ppi it
  would render at 360x216 px, which is unusable for print.

If you add a card, decide which of those it is before choosing a page size.
