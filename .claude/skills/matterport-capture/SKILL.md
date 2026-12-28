---
name: matterport-capture
description: Use when ingesting a Matterport link, choosing Showcase URL parameters, or designing a camera path for walkthrough footage. Covers which parameters strip the UI for clean capture, why the sidecar runs headed, and how an experienced agent sequences rooms.
---

# Matterport capture

## Links

`tourcast_core::parse_link` accepts a Showcase URL, an mpembed URL, or a bare
11-character model id. Before adding a host to `KNOWN_HOSTS`, check that `m=`
means the same thing there.

## URL parameters

`ModelId::capture_url` sets these.

| Param | Value | Effect |
|---|---|---|
| `portal` | `0` | Hides the navigation rings on the floor. **The highest-impact one**: they are the tell that this is a virtual tour. |
| `mls` | `2` | Strips branding and the About panel. |
| `hl` | `2` | Keeps the highlight reel collapsed. Falls back to `1` if the reel has a 360 view. |
| `mt` | `0` | Hides Mattertags. |
| `help` | `0` | Suppresses the first-run help overlay. |
| `gt` | `0` | Hides guided tour buttons. |
| `measurements` | `0` | Hides measurements. |
| `fp` | `0` | Hides the floor plan button. |
| `play` | `1` | Autostarts. |

Leave `dh` and `qs` at their defaults.

## The sidecar

It must run headed, on the graphics card; CLAUDE.md says why. `browser.ts`
prints the renderer it got and exits 4 on SwiftShader or llvmpipe. Under WSL2 it
sets the variables that reach the Windows driver; you supply `DISPLAY=:0`.
`TOURCAST_CHROMIUM` points it at another browser.

`capture` runs the compiled `capture/dist/record.js`. Run `make sidecar-build`
after editing anything in `capture/src/`; a stale build is refused.

If you add a pipeline stage, add a `Phase` in `tourcast_core` and report it
through `ProgressHandle::advance`, so the UI moves.

## The highlight reel

The default route. Things found by trying it:

- The opening flight takes about 11 seconds, and nothing responds until it ends.
- Play does nothing until Next has been clicked once, and may ignore a click
  while the camera is moving. It needs a real mouse click, not `.click()`.
- Each stop is one pan, then the picture holds still and fades while the next
  room loads. The playing bar's `transition-duration` is the pan's length, and
  the recorder films only the pan.
- `aria-label`, `alt` and `.story-tour-progress-bar` stay put. Other class names
  are hashed.

A tour without a reel makes the sidecar exit 3. Record once and recut the file:
see `walkthrough-video`, which also covers choosing stops and Matterport's terms.

## Camera path

Matterport moves sweep to sweep, so a path is a list of discrete beats:
`Advance`, `Rotate`, `Hold`. A sequence that reads well:

1. **Open on the dollhouse.** Hold about 6s, rotate about 40 degrees, hold 2s.
   Buyers cannot read a floor plan but understand a doll's house instantly.
2. **Enter through the front door.** Starting mid-room disorients.
3. **One pause per room**, ending on its best feature.
4. **Walk a loop** where the plan allows. Backtracking does not teach a layout.
5. **Primary suite last**, before any exterior. It is the closing argument.

Hold for 2–4s: less and the viewer cannot take the room in, more feels dead
without narration. Never rotate a full 360, which induces motion sickness.

## Provenance

The highlight reel belongs to the tour, so it needs no check. `tourcast build`
refuses to make a publishable cut from a `--camera-path` that is not
`Provenance::Verified` for that model id. Room order belongs to one space, so
another tour's path does not count. `--allow-unverified-path` overrides it;
previews are never blocked.

`CameraPath::unverified_default()` is a guess, used only for previews of tours
with no reel. To replace it, run
`tourcast probe <link> --out path.json` and pass the file with `--camera-path`.
`probe` reads the tour's rooms from the Model API at `api.matterport.com`,
which needs no GPU, only `MATTERPORT_TOKEN_ID` and `MATTERPORT_TOKEN_SECRET`
from the account that owns the tour. If the schema differs from the docs,
`--query <file>` replaces the query without a rebuild.

`probe` stamps its path `Verified`, but it orders the rooms by label and the
beats are relative moves. Read the list it prints, and watch the footage.
