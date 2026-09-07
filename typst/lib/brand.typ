// Brand tokens. Every card pulls from here so a colour change is one edit.

#let ink = rgb("#2C2C2A")
#let paper = rgb("#FDFCF8")
#let accent = rgb("#D85A30")
#let accent-l = rgb("#F0997B")
#let muted = rgb("#B4B2A9")
#let rule = rgb("#5F5E5A")

#let sans = "Liberation Sans"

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
