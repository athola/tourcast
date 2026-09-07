#import "lib/brand.typ": *

// Transparent-background overlay for the opening seconds of the cut.
// Render with `--format png` and composite over footage in ffmpeg.
#let d = listing()
// Must match the footage exactly: this is composited over it by ffmpeg, so a
// mismatch scales the overlay rather than erroring.
#set page(
  width: px(frame-width()),
  height: px(frame-height()),
  margin: 0pt,
  fill: none,
)
#set text(font: sans, fill: white)

#place(bottom + left, dx: 8%, dy: -12%)[
  #block(fill: ink.transparentize(15%), inset: 20pt, radius: 4pt)[
    #text(size: 34pt, weight: "bold")[#d.model_name]
    #v(-0.4em)
    #text(size: 20pt, fill: accent-l)[
      #d.beds bed · #d.baths bath · #d.square_feet sq ft
    ]
  ]
]
