#import "lib/brand.typ": *

#let d = listing()

// Width and height both come from tourcast-render. They used to be derived
// from width alone, which could not tell 1080x1920 (vertical) from 1080x1080
// (square) and silently rendered vertical cards as squares.
#set page(
  width: px(frame-width()),
  height: px(frame-height()),
  margin: 0pt,
  fill: ink,
)
#set text(font: sans, fill: white)

#place(top, rect(width: 100%, height: 14pt, fill: accent))

#pad(x: title-safe, y: title-safe)[
  #text(size: 78pt, weight: "bold")[#d.model_name]
  #v(-0.3em)
  #text(size: 34pt, fill: accent-l)[
    #d.beds bed · #d.baths bath · #d.square_feet sq ft
    #if d.dimensions != none [ · #d.dimensions ]
  ]
  #v(0.2em)
  #if d.builder != none [
    #text(size: 24pt, fill: muted)[Built by #d.builder]
  ]

  #v(1fr)
  #line(length: 100%, stroke: 1pt + rule)
  #v(0.6em)

  #text(size: 40pt, weight: "bold")[#d.agent.name]
  #v(-0.4em)
  #text(size: 26pt, fill: accent-l)[#d.agent.title · #d.agent.company]
  #v(0.2em)
  #text(size: 24pt, fill: muted)[
    #d.agent.phone \
    #lower(d.agent.email) \
    #d.agent.address · #d.agent.website
  ]
]
