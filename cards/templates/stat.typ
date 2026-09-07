// Mid-roll card: one statistic, held briefly over the footage.
#import "common.typ": *

#show: setup

#place(
  center + horizon,
  block(width: 460pt)[
    #align(center)[
      #text(size: 80pt, weight: "bold")[#input("headline")]
      #if input("subhead") != "" [
        #v(6pt)
        #text(size: 24pt, fill: accent, tracking: 2pt)[#upper(input("subhead"))]
      ]
    ]
  ],
)

#watermark()
