---
name: matterport-capture
description: Working on the Playwright capture sidecar or the tourcast-capture crate — recording Matterport walkthroughs, camera paths, sweep navigation, WebGL/headed-browser constraints. Use before touching capture/ or crates/tourcast-capture.
---

# Matterport capture

## The one rule

**Capture runs headed. Always.**

Matterport renders the space with WebGL. Headless Chromium has no GPU and falls
back to SwiftShader software rasterisation. The result is one of:

- a tour that never finishes loading,
- single-digit fps with visible tearing, or
- a black canvas with UI chrome drawn over it.

All three produce a video file of roughly the right length containing nothing
usable, which is why this fails *loudly* in two places instead of degrading:

- `capture/src/capture.mjs` hard-codes `headless: false` and exits non-zero when
  `DISPLAY` is unset.
- `tourcast_capture::Capturer::new` returns `CaptureError::NoDisplay` before
  spawning anything, so a misconfigured host fails in milliseconds rather than
  after a multi-minute capture.

Do not add a headless flag, a `--ci` mode, or an environment override. Someone
will switch it on to make a pipeline green and the corruption is silent.

**Corollary: capture cannot run in CI.** `make check` must never invoke it. Real
captures live behind `make capture-smoke`, which requires `DISPLAY`.

## Xvfb is not a full answer

`xvfb-run` provides a display, so the sidecar will start. Xvfb still has no GPU,
so you are back to software rendering unless the host exposes one. Use it only
on a GPU host.

## Protocol between crate and sidecar

The crate spawns `node capture/src/capture.mjs --headed --request '<json>'` and
reads newline-delimited JSON from stdout. Events are
`tourcast_capture::CaptureProgress`:

```json
{"event":"loading"}
{"event":"ready"}
{"event":"waypoint","index":0,"total":5,"label":"Entry"}
{"event":"finished","output":"/path/to/walkthrough.mp4"}
```

Unparseable stdout lines are logged at debug and ignored, so the sidecar can
print diagnostics freely. Anything the caller must act on goes in an event or
on stderr.

## Camera paths

Two things to keep straight:

1. **The default path is a guess.** Nobody has opened the reference tour to
   check its room order. `CameraPath::unverified_default` carries
   `Provenance::Unverified` and deliberately does not name rooms — a test in
   `camera.rs` enforces that. If you write a path that names rooms, you are
   asserting you checked. Mark it `Provenance::Verified { model_id }` and say
   which tour.

2. **Sweep addressing does not work yet.** Moving to a specific sweep ID needs
   the Matterport Showcase SDK, which needs an application key. Without one the
   sidecar uses keyboard navigation and follows the tour's own ordering. A
   waypoint's `sweep` field is accepted, logged as unhonoured on stderr, and
   otherwise ignored. Wiring up the SDK is the highest-value fix in this area.

## URL parameters

`TourRef::capture_url` appends `play=1&qs=1&help=0&brand=0`. These suppress the
splash screen, help overlay and branding, all of which would otherwise be burned
into the footage. If you change them, re-check a real capture — some are
undocumented and Matterport changes them.

## Checklist before you commit

- [ ] `make sidecar-check` (syntax only, launches nothing)
- [ ] `make check` still green and still does not invoke capture
- [ ] If you changed navigation, a real `make capture-smoke` on a GPU host
- [ ] No headless option introduced anywhere
