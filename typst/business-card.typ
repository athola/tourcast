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

// Full-bleed masthead in the house navy. Runs off all three edges so a
// wandering trim still leaves a clean band rather than a sliver of paper
// above it.
#let band-height = card-bleed + 0.44in
#place(top, rect(width: 100%, height: band-height, fill: navy))

// The company, reversed out of the band. Letterspaced to echo the badge,
// where HOME CENTER is set wide across the navy panel.
#place(
  top + left,
  dx: card-safe,
  dy: card-bleed + 0.165in,
  text(font: sans, size: 12pt, weight: "bold", fill: paper, tracking: 0.9pt)[
    #upper(d.agent.company)
  ],
)

// Brick keyline on the band's lower edge. Structure rather than decoration:
// it separates two colour fields that would otherwise meet at a hard seam,
// and it is the same red-against-navy relationship the badge uses.
#place(top, dy: band-height, rect(width: 100%, height: 1.6pt, fill: brick))

#place(
  top + left,
  dx: card-safe,
  dy: band-height + 0.26in,
  block(width: card-page.w - 2 * card-safe)[
    #text(font: sans, size: 14pt, weight: "bold")[#d.agent.name]
    #v(-0.45em)
    #text(font: sans, size: 8pt, fill: muted)[#d.agent.title]
  ],
)

// Contact block, bottom left, one line per kind of thing.
//
// Measured rather than guessed. The content area is 234pt. The address sets
// at 116pt and the website at 97pt, so together with a gap they need 222pt --
// which leaves 0.8pt for anything beside them. They cannot share a row with
// the phone at any phone size, so the pair gets the full width and the block
// reads as a left-aligned stack.
//
// Laid out as a grid rather than as paragraphs. Blank lines between the rows
// add paragraph spacing on top of any explicit gap, which grew the block
// upward until the phone was touching the job title; grid row gutters are the
// only spacing here, so the height is exactly what it looks like.
#place(
  bottom + left,
  dx: card-safe,
  dy: -card-safe,
  block(width: card-page.w - 2 * card-safe)[
    #set par(spacing: 0pt, leading: 0pt)
    #grid(
      columns: 1fr,
      row-gutter: (5pt, 4pt),
      // The action. Bold, ink, and the largest thing below the band: a card
      // that buries the phone in the same grey as the street address has
      // failed at the one job it has after it leaves your hand.
      text(font: sans, size: 11pt, weight: "bold")[#d.agent.phone],
      text(font: sans, size: 6.8pt, fill: muted)[#lower(d.agent.email)],
      // Address and website share this line, a step smaller than the email so
      // the pair lands near 212pt and keeps about 22pt of slack. At 6.8pt they
      // fit in 222pt, but 12pt of margin leaves no room for a longer street
      // address to arrive later without colliding.
      //
      // The star between them is lifted from the badge, which sets HOME CENTER
      // between two of them. A separator taken from the client's own mark is
      // the opposite of the generic middle dot it replaces.
      [
        #text(font: sans, size: 6.5pt, fill: muted)[#d.agent.address]
        #h(7pt)
        #text(font: sans, size: 5pt, fill: brick, baseline: -0.5pt)[★]
        #h(7pt)
        #text(
          font: sans,
          size: 6.5pt,
          fill: brick,
          weight: "bold",
        )[#d.agent.website]
      ],
    )
  ],
)
