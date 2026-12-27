---
name: tourcast-ui
description: Use when changing how the Tourcast web app looks, reads or behaves, or adding a screen to it. Covers the colours, type, layout, motion, wording and the states every screen needs.
---

# Tourcast's interface

Tourcast walks a camera through a home. The look comes from that walk: a run of
rooms seen through their doorways, in the pink and mint of a mid-century mobile
home. New screens come from the same place.

**The house is square and the camera is round.** Walls, fields, frames and
panels have square corners and a 3px wall. Only the camera, and the button that
sets it going, are round. This decides every corner.

The tokens are custom properties at the top of
`crates/tourcast-web/public/tourcast.css`. Use them; do not add near-copies.

## Colour

| Token | Use |
|---|---|
| `--pink` `#f7c1c9` | The page |
| `--mint` `#b5dfcb` | The wall behind the frame, and doorways and rooms not chosen |
| `--pine` `#0d3b2e` | Text and walls. Errors are white on pine |
| `--moss` `#2c5546` | Secondary text. The lightest text allowed on pink |
| `--white` `#fff` | Things to type in, and whatever is chosen |
| `--camera` `#c9211a` | The camera: where it is, and the button that makes the video |

Red is never an error and never body text: it is 3.6:1 on pink, enough for a
shape only. A choice always changes something besides its colour.

The darker tints in the scene stay in the scene. The end card keeps the dealer's
colours from `typst/lib/brand.typ`; never use those for the app, or the app's
for the card.

## Type

Two self-hosted families. Anybody sets headings, buttons and the names of
shapes. Archivo sets everything else. Sentence case throughout.

Anybody has a width axis, and **width means the shape of the video**. The
headline is tall and narrow for a vertical video and double-wide for a landscape
one. `data-shape` on `.page` drives it. The headline's box is a fixed height, so
changing shape never moves the control under a thumb; a new headline must fit it
at 320px in all three shapes.

## Layout

- On a desk the frame has the left wall to itself and the questions scroll on
  the right. On a phone the frame follows the shape question.
- The dock stays at the bottom of both screens. It holds the video from end to
  end as a floor plan. On the form it also holds the one red button.
- The plan is to scale: a room is as wide as its time on screen, from `STOPS` in
  `stage.rs`. Change that with `CameraPath::unverified_default`. The rooms have
  no names because nobody has checked which rooms they are.
- Settings are questions in the user's words, on the open page. No cards.
- Anything that changes the video shows in the frame as it changes.

`EndCard` and `Watermark` in `stage.rs` redraw `typst/endcard.typ` and the
`drawtext` filter in `tourcast-video`. Change each with its original, then
compare a screenshot with a rendered card.

## Motion

While a job runs, the scene walks from room to room, and the camera crosses the
plan while the walkthrough records. Neither is a progress bar, so never word it
as one. Arriving at a scene takes one step forward. Everything else answers an
action: 140ms on a press, 200ms on a reveal, 420ms on a change of shape, always
`--ease-out`. Reduced motion stops all of it.

## Words

- Say what the person gets: "video", not "cut", "job" or "render".
- An action keeps its name: "Make the video" leads to "Your video is ready".
- An error says what is wrong and what to do. Show `message(error)`, never the
  error itself, which carries Leptos's own prefix.
- Never claim more than is known. No tour has been opened to check the route, so
  the app says to watch the whole video first.

## Before calling a screen done

Check it in a browser at 320px, 390px and 1280px, by keyboard, and after a
reload. Cover empty, wrong, waiting, running, finished, failed, and the server
being away. Nothing focused may sit under the dock.

Rights always start at preview. Do not remember, prefill or infer the answer.
