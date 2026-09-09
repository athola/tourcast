// Brand tokens. Every card pulls from here so a colour change is one edit.
//
// SOURCED FROM THE DEALER'S OWN SITE. Sampled on 2026-09-09 from a screenshot
// of longviewhomecenter.com supplied by the operator, by taking the dominant
// solid-fill colour of each region rather than an average — an average drags
// a colour toward grey by including every anti-aliased edge pixel.
//
// Their identity is East Texas made literal: a shield badge holding a pump
// jack against pine trees, LONGVIEW in brick red over a cream sunburst,
// HOME CENTER reversed out of a navy band between two stars. Navy carries it;
// the red is for emphasis only, which is how the badge itself uses it.
//
// The navy below is the same value as the site's primary call-to-action
// button (115,544 sampled pixels agreeing to within 3/255), so it is their
// house colour rather than one shade of it.
#let navy = rgb("#345478")
#let brick = rgb("#A85040")
#let paper = rgb("#F0ECE4")

// Derived from the sampled palette, not taken from the screenshot: a text
// black and a mid tone need to sit under body copy, and the badge has no
// value doing that job. Both are the navy pushed dark and desaturated so they
// belong to the same family.
#let ink = rgb("#16243A")
#let muted = rgb("#6E7C8C")
#let rule = rgb("#D5D0C4")

// Names the video cards use. Kept as aliases so this file stays the single
// place a colour is decided.
#let field = navy
#let accent = brick
#let accent-l = paper

// Their site sets everything but the badge in a bold grotesque, and the badge
// wordmark is a slab display face. So the cards are sans throughout: a serif
// name would be a typeface they do not use anywhere.
#let sans = "DejaVu Sans"
#let serif = "DejaVu Serif"

// Read the listing JSON handed in by tourcast-render.
//
// Typst resolves a relative path against the file that reads it -- this one,
// in typst/lib/ -- not against `--root`. A bare relative path therefore looks
// for `typst/lib/<path>` and fails. Leading "/" anchors at the project root,
// which is what tourcast-render passes `--root` as.
#let listing() = {
  let path = sys.inputs.at("data")
  json(if path.starts-with("/") { path } else { "/" + path })
}

// Output density used by tourcast-render for screen cards.
//
// Typst page sizes are physical, and rendering happens at `--ppi`, so one
// output pixel is 72/ppi points. Use `px()` for any card that has to line up
// with video dimensions; changing this without changing `ppi_for` in
// tourcast-render silently rescales every card.
#let ppi = 96.0
#let px(n) = n * (72.0 / ppi) * 1pt

// Page dimensions in pixels, as handed in by tourcast-render.
#let frame-width() = int(sys.inputs.at("width", default: "1920"))
#let frame-height() = int(sys.inputs.at("height", default: "1080"))

// Broadcast title-safe inset: keep text off the edges so platform UI
// (captions bar, profile chrome) does not sit on top of it.
#let title-safe = 8%

// Print geometry for the business card, in one place so the trim and the
// safe area cannot drift apart.
//
// A 3.5x2in card with 0.125in bleed on every side. Art runs to the bleed
// edge; nothing that must survive goes within 0.125in of the trim line,
// because guillotines wander by about that much.
#let card-trim = (w: 3.5in, h: 2in)
#let card-bleed = 0.125in
#let card-page = (
  w: card-trim.w + 2 * card-bleed,
  h: card-trim.h + 2 * card-bleed,
)
// Distance from the page edge to the safe area: the bleed, plus the same
// again inside the trim line.
#let card-safe = card-bleed * 2
