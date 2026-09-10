---
name: matterport-capture
description: Use when ingesting a Matterport link, choosing Showcase URL parameters, or designing a camera path for walkthrough footage. Covers which parameters strip the UI for clean capture, why the sidecar runs headed, and how an experienced agent sequences rooms.
---

# Matterport capture

## Link forms to accept

`tourcast_core::parse_link` accepts three shapes: a full Showcase URL, an
mpembed URL, and a bare 11-character model id. Do not add hosts to
`KNOWN_HOSTS` without checking that the `m=` parameter means the same thing
there.

## URL parameters that matter for capture

These are the ones that change whether footage looks like video or like a
screen recording. Defaults live in `ShowcaseOptions::default()`.

| Param | Value | Effect |
|---|---|---|
| `portal` | `0` | Hides the navigation rings on the floor. **The single highest-impact one** — floating circles are the tell that this is a virtual tour. |
| `mls` | `2` | Strips branding and removes the top-left About panel after load. |
| `hl` | `2` | Keeps the highlight reel collapsed. Only works if the reel has no 360 view; otherwise it falls back to `hl=1`. |
| `mt` | `0` | Hides Mattertags. |
| `help` | `0` | Suppresses the first-run help overlay. |
| `gt` | `0` | Hides guided tour buttons. |
| `play` | `1` | Autostarts. Redundant for direct links, needed in iframes. |

Leave `dh` and `qs` at their defaults. The dollhouse fly-in is the best
opening shot available and `qs=1` would skip it.

## Why the sidecar runs headed

Matterport is WebGL. Headless Chromium falls back to SwiftShader software
rasterization and renders at single-digit frames per second. Footage is
unusable. Never set `headless: true` in `capture/src/record.ts`.

For the same reason, capture cannot run in a CI container without a GPU.
Gate any capture-dependent test behind a feature flag or mark it ignored.

## Camera path

Matterport moves sweep to sweep, so model the path as discrete beats, not
continuous camera position. `Beat::Advance`, `Beat::Rotate`, `Beat::Hold`.

Sequencing that reads well, in order:

1. **Open on the dollhouse.** Hold ~6s through the fly-in, rotate ~40
   degrees, hold 2s. Buyers cannot read a floor plan but understand a
   doll's house instantly.
2. **Enter through the front door.** People need to arrive somewhere.
   Starting mid-room disorients.
3. **One pause per room**, ending on that room's best feature.
4. **Walk a loop** where the plan allows. A loop teaches the layout;
   backtracking does not.
5. **Master suite last**, before any exterior. It is the closing argument.

Do not rotate a full 360 in each room. It reads as nervous and induces
motion sickness. Rotate to a feature, stop, hold.

Holds should be 2–4s. Under 2s the viewer cannot take the room in; over 4s
without narration feels dead.

## Rights

A Matterport link being publicly viewable does not grant the right to
record it and republish the footage commercially. For any tour the operator
does not own — builder model homes especially — get written permission
before shipping content. Surface this in the UI at ingest.


## The DISPLAY guard

Both sides refuse to start without a display, and both do it *before*
launching anything:

- `capture/src/record.ts` throws from `requireDisplay()`.
- `tourcast_capture::capture` returns `CaptureError::NoDisplay`.

This is not belt-and-braces for its own sake. A capture is minutes of
wall-clock; discovering a missing display halfway through wastes all of it,
and the failure would otherwise be silent — Playwright starts happily on a
display-less host and Matterport then renders through SwiftShader, producing
a video file of the right length containing nothing usable.

`xvfb-run` provides a display, so the guard passes, but Xvfb has no GPU. Use
it only on a host that exposes one.

## Reading a tour does not need a GPU

Recording footage needs one, because Matterport draws through WebGL. Knowing
what is *in* the tour does not: the Model API is GraphQL over HTTP at
`api.matterport.com` and returns sweeps with labels, positions, and floor and
room associations as plain JSON. No rendering, no display, no GPU, and it runs
in CI.

That is the route to a `Provenance::Verified` camera path, and it is built:
`tourcast probe <link>` fetches the locations, groups them into rooms, orders
them and writes a path stamped for that model id. It needs an account-scoped
API key, so whoever owns the tour has to issue one. Do not assume the only way
to learn a room order is to watch a capture — that conflates two separate
problems and sends you after hardware you may not need.

Two cautions when you first use it. The query has never run against the live
endpoint from here, so start with `--print-query` and check it in Matterport's
GraphiQL console; `--query <file>` overrides it without a rebuild. And the
rooms it returns are real while the order it walks them in is a heuristic over
their labels, so read the list it prints before trusting the path.

## The default camera path is a guess

`default_walkthrough()` has a deliberate *shape* — hold, rotate, advance,
hold — that matches how Matterport moves sweep to sweep, and it opens on a
hold so the dollhouse fly-in is the first thing the viewer sees. A test
enforces that.

The *ordering* is not verified: nobody has opened the reference tour to check
its room order. That is why the beats are relative moves rather than named
rooms, and why `default_walkthrough_provenance()` returns
`Provenance::Unverified`. If you write a path that assumes a specific room
order, you are asserting you checked it — return
`Provenance::Verified { model_id }` and say which tour.

That assertion is now load-bearing. `tourcast build` refuses to produce a cut
under `--rights owner` or `--rights licensed` unless the path is
`Provenance::Verified` for the model being captured. A path verified against a
*different* tour does not satisfy it: room order belongs to one space, and
carrying a path between tours is exactly the mistake worth blocking. Supply a
checked path as JSON with `--camera-path`, or accept the guess deliberately
with `--allow-unverified-path`. Preview cuts are never blocked — a guess is
fine for something nobody ships.

## The sidecar is compiled, not interpreted

`tourcast_capture::capture` runs `node capture/dist/record.js`, not the
TypeScript source. A fresh checkout has no `dist/`, so capture fails until
`make sidecar-build` runs. `make tools` and `make capture-smoke` both handle
it. If you edit `src/record.ts`, rebuild before capturing. You will now be told:
`tourcast_capture::capture` compares mtimes and returns
`CaptureError::SidecarStale` when the source is newer than the build, because
the alternative is a capture that succeeds, takes its usual several minutes,
and silently exercises the previous version.

## Jobs, not requests

Capture is driven through `tourcast-jobs`, not called inline from a handler:
it takes minutes, past any request timeout. If you add a stage, add a
`Phase` in `tourcast_core::job`, update `progress()` and `label()`, and
report it through `ProgressHandle::advance` so the UI moves.
