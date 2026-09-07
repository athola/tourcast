// Brand tokens. Every card pulls from here so a colour change is one edit.
//
// ⚠ UNVERIFIED AGAINST THE DEALER'S ACTUAL BRAND.
// longviewhomecenter.com is blocked by this environment's network policy, so
// nobody on this side has seen Longview Home Center's real colours, logo or
// typefaces. The values below are a direction chosen for the trade — an East
// Texas manufactured-home dealer — not a match to their identity. Replace
// them with the real ones and every card updates; that is what this file is
// for. Until then, do not describe output as being in their brand.

// A light card, deliberately. A dark ground looks good on screen and prints
// badly at this size: heavy ink coverage on a 3.5x2in card scuffs at the
// edges, shows every fingerprint, and costs more. Dealers hand these out by
// the hundred.
#let paper = rgb("#EFEEE9")
#let ink = rgb("#1C2B26")
#let field = rgb("#2F5D50")
#let brass = rgb("#B07D2B")
#let muted = rgb("#6B7A74")

// Kept so the video cards, which sit over footage rather than paper, still
// have a light value to work with.
#let accent = brass
#let accent-l = rgb("#D9B15C")
#let rule = rgb("#C9C6BC")

// Two families, clearly distinct. The serif carries the people — a name and a
// company are the trust elements on a card like this — and the sans carries
// the data, which only has to be read accurately.
#let serif = "Libertinus Serif"
#let sans = "DejaVu Sans"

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
