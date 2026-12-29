#import "lib/brand.typ": *

#let d = listing()
// The web form lets some of these be blank.
#let dotted(..parts) = parts.pos().filter(p => p != "").join(" · ")

#set page(
  width: px(frame-width()),
  height: px(frame-height()),
  margin: 0pt,
  fill: ink,
)
#set text(font: sans, fill: white)

#place(top, rect(width: 100%, height: 14pt, fill: brick))

#pad(x: title-safe, y: title-safe)[
  #text(size: 78pt, weight: "bold")[#d.model_name]
  #v(-0.3em)
  #text(size: 34pt, fill: paper)[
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
  #text(size: 26pt, fill: paper)[#dotted(d.agent.title, d.agent.company)]
  #v(0.2em)
  #text(size: 24pt, fill: muted)[
    #d.agent.phone \
    #if d.agent.email != "" [#lower(d.agent.email) \ ]
    #dotted(d.agent.address, d.agent.website)
  ]
]
