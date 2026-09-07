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
      // Separated by space rather than a middle dot: a dot between two unlike
      // things reads as decoration, and joined meta strings are one of the
      // commonest tells of generated layout.
      [
        #text(font: sans, size: 6.5pt, fill: muted)[#d.agent.address]
        #h(11pt)
        #text(
          font: sans,
          size: 6.5pt,
          fill: brass,
          weight: "bold",
        )[#d.agent.website]
      ],
    )
  ],
)
