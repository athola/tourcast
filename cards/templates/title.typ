// Opening card: property name over the first seconds of the walkthrough.
#import "common.typ": *

#show: setup

#place(
  left + bottom,
  dx: 48pt,
  dy: -180pt,
  block(width: 440pt)[
    #text(size: 54pt, weight: "bold")[#input("headline")]
    #if input("subhead") != "" [
      #v(10pt)
      #text(size: 26pt, fill: accent)[#input("subhead")]
    ]
  ],
)

#watermark()
