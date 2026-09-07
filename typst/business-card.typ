#import "lib/brand.typ": *

// 3.5in x 2in with 0.125in bleed on every side.
#let d = listing()
#set page(width: 3.75in, height: 2.25in, margin: 0pt, fill: ink)
#set text(font: sans, fill: white)

#place(top, rect(width: 100%, height: 5pt, fill: accent))

// Content sits inside the safe area, 0.125in bleed + 0.125in margin.
#pad(0.25in)[
  #text(size: 15pt, weight: "bold")[#d.agent.name]
  #v(-0.5em)
  #text(size: 9pt, fill: accent-l)[#d.agent.title]
  #v(0.3em)
  #line(length: 100%, stroke: 0.5pt + rule)
  #v(0.3em)
  #text(size: 10pt, weight: "bold")[#d.agent.company]
  #v(-0.4em)
  #text(size: 7.5pt, fill: muted)[
    #d.agent.phone \
    #d.agent.email \
    #d.agent.address · #d.agent.website
  ]
]
