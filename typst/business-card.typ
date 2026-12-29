#import "lib/brand.typ": *

// Front of the business card. The company reads first, then the phone number:
// that is what someone wants from it later.
#let d = listing()

#set page(
  width: card-page.w,
  height: card-page.h,
  margin: 0pt,
  fill: paper,
)
#set text(font: sans, fill: ink)

// Masthead band, bled off three edges, with a brick keyline under it.
#let band-height = card-bleed + 0.44in
#place(top, rect(width: 100%, height: band-height, fill: navy))
#place(top, dy: band-height, rect(width: 100%, height: 1.6pt, fill: brick))
#place(
  top + left,
  dx: card-safe,
  dy: card-bleed + 0.165in,
  text(size: 12pt, weight: "bold", fill: paper, tracking: 0.9pt)[
    #upper(d.agent.company)
  ],
)

#place(
  top + left,
  dx: card-safe,
  dy: band-height + 0.26in,
  block(width: card-page.w - 2 * card-safe)[
    #text(size: 14pt, weight: "bold")[#d.agent.name]
    #v(-0.45em)
    #text(size: 8pt, fill: muted)[#d.agent.title]
  ],
)

// Contact block. A grid, because its gutters are then the only spacing; and
// full width, because the address and website need about 212 of the 234pt to
// share a line. The star between them comes from the dealer's badge.
#place(
  bottom + left,
  dx: card-safe,
  dy: -card-safe,
  block(width: card-page.w - 2 * card-safe)[
    #set par(spacing: 0pt, leading: 0pt)
    #grid(
      columns: 1fr,
      row-gutter: (5pt, 4pt),
      text(size: 11pt, weight: "bold")[#d.agent.phone],
      text(size: 6.8pt, fill: muted)[#lower(d.agent.email)],
      [
        #text(size: 6.5pt, fill: muted)[#d.agent.address]
        #h(7pt)
        #text(size: 5pt, fill: brick, baseline: -0.5pt)[★]
        #h(7pt)
        #text(size: 6.5pt, fill: brick, weight: "bold")[#d.agent.website]
      ],
    )
  ],
)
