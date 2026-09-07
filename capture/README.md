# capture/

The Playwright sidecar. Driven by `tourcast-capture`, which spawns it and reads
newline-delimited JSON progress events from stdout.

## This runs headed. That is not negotiable.

Matterport renders the space with WebGL. Headless Chromium has no GPU and falls
back to SwiftShader software rasterisation, which gives you one of:

* a tour that never finishes loading,
* a few frames per second with visible tearing, or
* a black canvas with the UI chrome drawn over it.

None of those produce footage you can publish, so the sidecar refuses to start
headless rather than silently recording garbage for several minutes.

The consequences are load-bearing:

* **Capture cannot run in CI.** There is no display there. `make check` does not
  invoke it, and it must stay that way.
* A display is required. On a workstation that is your desktop session. On a
  server, `xvfb-run` provides a display, but Xvfb alone still has no GPU — pair
  it with a host that exposes one, or accept degraded footage.

## Setup

```
cd capture
npm install
npx playwright install chromium
```

## Running by hand

```
DISPLAY=:0 node src/capture.mjs --headed --request "$(cat request.json)"
```

Where `request.json` matches `tourcast_capture::CaptureRequest`.

## Known limitation: camera control

Full programmatic camera control needs the Matterport Showcase SDK, which
requires an application key. Without one this sidecar drives the tour with
keyboard navigation, which follows the tour's own sweep ordering rather than a
route you choose. See `moveToWaypoint` in `src/capture.mjs`.
