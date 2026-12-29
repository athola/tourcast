// Brand tokens. Every card pulls from here so a colour change is one edit.

// Longview Home Center's own colours, sampled from a screenshot of their site.
// Navy carries the design; brick is for emphasis only.
#let navy = rgb("#345478")
#let brick = rgb("#A85040")
#let paper = rgb("#F0ECE4")

// Derived from the navy for text and rules; not on their site.
#let ink = rgb("#16243A")
#let muted = rgb("#6E7C8C")
#let rule = rgb("#D5D0C4")

#let sans = "DejaVu Sans"

// The listing and frame size, as handed in by tourcast-render.
#let listing() = json(bytes(sys.inputs.listing))
#let frame-width() = int(sys.inputs.width)
#let frame-height() = int(sys.inputs.height)

// Output pixels to points, for cards that must match a video frame. Must agree
// with the screen-card ppi in tourcast-render, or every card is rescaled.
#let ppi = 96.0
#let px(n) = n * (72.0 / ppi) * 1pt

// Keeps text clear of the platform's own controls.
#let title-safe = 8%

// Print geometry: a 3.5x2in card with 0.125in bleed on every side.
#let card-bleed = 0.125in
#let card-page = (w: 3.5in + 2 * card-bleed, h: 2in + 2 * card-bleed)
// Page edge to safe area: the bleed, plus the same again inside the trim line,
// because guillotines wander.
#let card-safe = card-bleed * 2
