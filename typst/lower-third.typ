#import "lib/brand.typ": *

// Transparent overlay for the opening seconds of a cut. Nothing composites it
// automatically.
#let d = listing()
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
    #text(size: 20pt, fill: paper)[
      #d.beds bed · #d.baths bath · #d.square_feet sq ft
    ]
  ]
]
