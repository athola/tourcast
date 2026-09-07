// Closing card: call to action and attribution.
#import "common.typ": *

#show: setup

#place(
  center + horizon,
  block(width: 460pt)[
    #align(center)[
      #text(size: 46pt, weight: "bold")[#input("headline")]
      #if input("subhead") != "" [
        #v(14pt)
        #text(size: 24pt, fill: accent)[#input("subhead")]
      ]
      #v(40pt)
      #text(size: 16pt, fill: rgb("#ffffffaa"))[Captured with tourcast]
    ]
  ],
)

#watermark()
