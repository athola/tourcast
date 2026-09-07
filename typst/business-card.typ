#import "lib/brand.typ": *

// Front of the 3.5x2in business card, with 0.125in bleed on every side.
//
// Hierarchy is set by what a customer actually does with this card. They meet
// someone on a lot, take the card, and later want to ring the place. So the
// company reads first and from across a desk, the phone number is the largest
// thing in the data block, and the person sits between the two. Everything
// else is reference.
#let d = listing()

#set page(
  width: card-page.w,
  height: card-page.h,
  margin: 0pt,
  fill: paper,
)
#set text(font: sans, fill: ink)

// Full-bleed masthead. Runs off all three edges so a wandering trim still
// leaves a clean band rather than a sliver of paper above it.
#let band-height = card-bleed + 0.44in
#place(
  top,
  rect(width: 100%, height: band-height, fill: field),
)

// The company, reversed out of the band. Set in the serif and given a little
// tracking: at this size the letterforms need the air, and it is the one
// element meant to be legible at arm's length.
#place(
  top + left,
  dx: card-safe,
  dy: card-bleed + 0.155in,
  text(font: serif, size: 12.5pt, weight: "bold", fill: paper, tracking: 0.4pt)[
    #d.agent.company
  ],
)

// A single brass keyline sitting on the band's lower edge. It is structure,
// not decoration: it separates two colour fields that would otherwise meet at
// a hard seam, and it is where a printer's trim error becomes visible rather
// than invisible.
#place(
  top,
  dy: band-height,
  rect(width: 100%, height: 1.6pt, fill: brass),
)

#place(
  top + left,
  dx: card-safe,
  dy: band-height + 0.26in,
  block(width: card-page.w - 2 * card-safe)[
    #text(font: serif, size: 15pt, weight: "bold")[#d.agent.name]
    #v(-0.60em)
    #text(
      font: serif,
      size: 8.5pt,
      style: "italic",
      fill: muted,
    )[#d.agent.title]
  ],
)

// Everything below the band is one grid rather than four independent
// placements. The first draft positioned the phone, email, address and
// website separately and the email ran straight through the website: with
// absolute coordinates a long value silently overlaps its neighbour instead
// of reflowing.
#place(
  bottom + left,
  dx: card-safe,
  dy: -card-safe,
  block(width: card-page.w - 2 * card-safe)[
    #grid(
      // The email gets a row to itself spanning both columns; the website
      // moves under the address.
      //
      // Measured, not guessed. The content area is 234pt. The website sets at
      // roughly 93pt and the gutter takes 11pt, leaving about 130pt -- but
      // `jareth.guerra@longviewhomecenter.com` needs about 138pt at a legible
      // size, and an email has no break opportunity, so beside the website it
      // overflowed rather than wrapped. Across the full width it has 234pt.
      columns: (1fr, auto),
      column-gutter: 0.15in,
      row-gutter: 0.36em,
      align: (left + bottom, right + bottom),
      // The action. Bold, ink, and the largest thing below the band: a card
      // that buries the phone in the same grey as the street address has
      // failed at the one job it has after it leaves your hand.
      text(font: sans, size: 11pt, weight: "bold")[#d.agent.phone],
      // Address stacked rather than joined with a separator. It is a postal
      // address, and someone scanning for a street reads two lines faster
      // than one run-on.
      block[
        #set par(leading: 0.5em)
        #align(right)[
          #text(font: sans, size: 6.8pt, fill: muted)[#d.agent.address]
          #linebreak()
          #text(
            font: sans,
            size: 6.8pt,
            fill: brass,
            weight: "bold",
          )[#d.agent.website]
        ]
      ],
      grid.cell(colspan: 2, text(font: sans, size: 6.8pt, fill: muted)[
        #lower(d.agent.email)
      ]),
    )
  ],
)
