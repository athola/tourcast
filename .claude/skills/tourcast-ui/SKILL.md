---
name: tourcast-ui
description: Use when changing how the Tourcast web app looks, reads or behaves, or adding a screen to it. Covers the colours, type, layout, motion, wording and the states every screen needs.
---

# Tourcast's interface

Tourcast turns a tour of a home into a video. The look comes from a
manufactured home on its way to the buyer: the "wide load" sign, the road, an
overcast sky. New screens come from the same place.

The tokens are custom properties at the top of
`crates/tourcast-web/public/tourcast.css`. Use them; do not add near-copies.

## Colour

| Token | Use |
|---|---|
| `--sign` `#ffc91f` | The banner, the current choice or step, a caution, the main button |
| `--black` `#000` | Text, sign borders, the selected part of the timeline |
| `--overcast` `#e9eef0` | The page |
| `--white` `#fff` | Things to type in or pick |
| `--slate` `#465158` | Secondary text. The lightest text allowed on the page |
| `--line` `#7c888e` | Borders of things not chosen |
| `--flag` `#b3261e` | Errors only |

Sky, verge and asphalt belong to the scene inside the frame. The end card keeps
the dealer's colours from `typst/lib/brand.typ`; never use those for the app, or
the app's for the card.

Yellow means "here" or "take care". If two unrelated things on a screen are
yellow and neither is chosen or urgent, one is wrong.

## Type

Overpass, self-hosted, which descends from US highway sign lettering. One
family; weight does the work: 800 for headings and buttons, 700 for labels, 400
for the rest. Its capitals sit high in the line, so boxes need a little less
padding below than above. Sentence case throughout.

## Layout

- One banner per screen, at the top. It holds the headline, and the field that
  starts everything.
- The frame shows the video in its real proportions. Settings sit beside it on a
  desk. On a phone it follows the shape question, so changing shape never moves
  the control under a thumb.
- Settings are questions in the user's words, on the open page. No cards.
- Anything that changes the video shows in the frame as it changes.

`EndCard` and `Watermark` in `stage.rs` redraw `typst/endcard.typ` and the
`drawtext` filter in `tourcast-video`. Change each with its original, then
compare a screenshot with a rendered card.

## Motion

The road moves while a job runs, and stops when it does. That is the one
animation that plays by itself. Everything else answers an action: 140ms on a
press, 200ms on a reveal, always `--ease-out`, only `transform` and `opacity`.
Reduced motion stops the road.

## Words

- Say what the person gets: "video", not "cut", "job" or "render".
- An action keeps its name: "Make the video" leads to "Your video is ready".
- An error says what is wrong and what to do. Show `message(error)`, never the
  error itself, which carries Leptos's own prefix.
- Never claim more than is known. No tour has been opened to check the route, so
  the app says to watch the whole video first.

## Before calling a screen done

Check it in a browser at 390px and 1280px, by keyboard, and after a reload.
Cover empty, wrong, waiting, running, finished, failed, and the server being
away.

Rights always start at preview. Do not remember, prefill or infer the answer.
