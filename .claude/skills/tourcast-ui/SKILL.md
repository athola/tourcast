---
name: tourcast-ui
description: Use when changing how the Tourcast web app looks, reads or behaves, or adding a screen to it. Covers the colours, type, layout, motion, wording and the states every screen needs.
---

# Tourcast's interface

Clean and plain, in the manner of Longview Home Center's site: white page, navy
for anything you act on, brick for emphasis only, one bold sans. The video is
the only picture on the page. When in doubt, take something away.

Tourcast borrows the dealer's colours, not their identity. Do not use their
name, badge or artwork in the app.

The tokens are custom properties at the top of
`crates/tourcast-web/public/tourcast.css`. Use them; do not add near-copies.

## Colour

| Token | Use |
|---|---|
| `--white` `#fff` | The page |
| `--navy` `#345478` | The masthead, buttons, and whatever is chosen |
| `--brick` `#a85040` | The line under the masthead, and errors. Nothing else |
| `--paper` `#f0ece4` | A caution or a log, set apart from the page |
| `--ink` `#16243a` | Text |
| `--slate` `#55636f` | Secondary text. The lightest text allowed |
| `--line` `#83909c` | Borders of fields and of things not chosen |

Navy, brick, paper and ink match `typst/lib/brand.typ`; change them together.

## Type

Archivo, self-hosted. 800 for the headline, 700 for questions and buttons, 600
for labels, 400 for the rest. Sentence case throughout.

## Layout

- On a desk the frame stays on the left and the questions scroll on the right.
  On a phone the frame follows the shape question.
- The dock stays at the bottom of the form. It says what will be made and holds
  the one filled button.
- Settings are questions in the user's words, on the open page. No cards, no
  shadows, no boxes around groups.
- Help that only some people need goes behind an info button beside the question,
  as in `RightsInfo`. It opens on a press, never on hover alone, and in the
  page, so it never covers the answers. Anything everyone must know stays on the
  page.
- Anything that changes the video shows in the frame as it changes.

`EndCard` and `Watermark` in `stage.rs` redraw `typst/endcard.typ` and the
`drawtext` filter in `tourcast-video`. Change each with its original, then
compare a screenshot with a rendered card.

## Motion

While a job runs, the scene walks from room to room. It is not a progress bar,
so never word it as one. Nothing else moves by itself. Changes answer an action
in 140ms to 200ms with `--ease-out`. Reduced motion stops the walk.

## Words

- Say what the person gets: "video", not "cut", "job" or "render".
- An action keeps its name: "Make the video" leads to "Your video is ready".
- An error says what is wrong and what to do. Show `message(error)`, never the
  error itself, which carries Leptos's own prefix.
- Never claim more than is known. No tour has been opened to check the route, so
  the app says to watch the whole video first.

## Before calling a screen done

Check it in a browser at 320px, 390px and 1280px, on an opened foldable
(890x626 and 626x890) and a phone on its side (678x466), by keyboard, and after a
reload. Cover empty, wrong, waiting, running, finished, failed, and the server
being away. Nothing focused may sit under the dock.

Rights always start at preview. Do not remember, prefill or infer the answer.
