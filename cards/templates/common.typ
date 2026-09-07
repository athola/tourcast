// Shared setup for every tourcast card.
//
// Cards are transparent PNG overlays composited onto 1080x1920 footage by
// ffmpeg. The page is 540pt x 960pt rendered at 144 ppi, which lands exactly on
// 1080x1920 px while giving text 2x supersampling, so it stays crisp over
// moving video. Changing either number without changing the other will produce
// overlays that ffmpeg silently scales.

#let card-width = 540pt
#let card-height = 960pt

#let ink = rgb("#ffffff")
#let shadow = rgb("#00000066")
#let accent = rgb("#48e0b0")

// Inputs arrive from `typst compile --input key=value`.
#let input(key) = sys.inputs.at(key, default: "")

#let is-watermarked = input("watermark") == "1"

#let setup(body) = {
  set page(
    width: card-width,
    height: card-height,
    fill: none,
    margin: 0pt,
  )
  set text(font: ("Inter", "Helvetica", "DejaVu Sans"), fill: ink)
  body
}

// Preview-only renders are watermarked because a publicly viewable Matterport
// tour is not licensed for commercial republication. This mark is what stops an
// unlicensed cut being mistaken for a publishable one once it leaves the
// pipeline, so do not make it subtle.
#let watermark() = {
  if is-watermarked {
    place(
      center + horizon,
      rotate(-24deg, text(
        size: 46pt,
        weight: "bold",
        fill: rgb("#ffffff33"),
        "PREVIEW - NOT LICENSED FOR PUBLICATION",
      )),
    )
  }
}
