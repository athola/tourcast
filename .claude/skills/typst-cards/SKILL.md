---
name: typst-cards
description: Use when editing anything under typst/, adding a card template, or changing how tourcast-render invokes the Typst CLI. Covers the data contract, page sizing for pixel-exact output, brand tokens, and print bleed.
---

# Typst cards

## Data contract

`tourcast-render` passes three inputs: `listing`, a `Listing` as JSON, and the
frame's `width` and `height` in pixels. Read them with `listing()`,
`frame-width()` and `frame-height()` from `typst/lib/brand.typ`.

A template that reads a field `Listing` does not have fails to compile, which
`make typecheck-typst` catches.

## Page sizing

Typst pages are physical, so output pixels are page size times ppi.

- **Screen cards** (`endcard`, `lower-third`) match a video frame exactly. Set
  the page with `px(frame-width())` and `px(frame-height())`, always both:
  vertical and square share a width. `ppi` in `brand.typ` must equal the ppi in
  `Card::template`, or every card comes out the wrong size with no error.
- **The business card** is print, at 300 ppi: 3.5x2in plus 0.125in of bleed per
  side. Backgrounds run to the page edge; text stays inside `card-safe`.

## Long values overflow

An email address or URL has no break opportunity, so Typst runs it through
whatever sits beside it without a warning. Put it in a grid cell, never at
absolute coordinates beside another value. If it does not fit, give it its own
row rather than shrinking it below about 6.5pt, the floor for print.

## Brand tokens

All colours and fonts live in `typst/lib/brand.typ`; never hardcode one in a
template. The palette is Longview Home Center's own, sampled from their site.
If you resample, take the dominant fill of a region rather than its average,
which anti-aliased edges drag toward grey. Navy carries the design and brick is
for emphasis only, as on their badge. Their site is sans-serif throughout.

## The watermark is not a card's job

`tourcast-video` burns it over the whole cut, because the cut is what gets
uploaded. Do not add one to a template.

## Checking your work

`make typecheck-typst` proves a template compiles, not that it looks right.
`make smoke` renders the end card and business card and checks their pixels.
Look at the render too.
