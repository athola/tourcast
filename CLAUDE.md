# Tourcast

Ingests a Matterport link and produces social-ready video: captured
walkthrough footage, Typst-rendered cards, assembled with ffmpeg.
[README.md](README.md) has the architecture; `make help` lists the commands.

## Before you start

Read the skill in `.claude/skills/` that covers what you are touching:

- `matterport-capture` — link ingest, URL parameters, camera paths, `probe`
- `walkthrough-video` — what may be done to the pictures, shots, disclosure,
  Matterport's terms
- `typst-cards` — anything under `typst/`, the render data contract
- `tourcast-ui` — how the web app looks, reads and behaves
- `rust-leptos-workspace` — crates, features, dependency and toolchain versions
- `webapp-testing`, `frontend-design`, `brand-guidelines` — vendored

Run `make check` before pushing, and `make smoke` if you touched cards or
video. CI runs both.

## Hard constraints

- **The capture sidecar must run headed.** Matterport is WebGL; headless
  Chromium falls back to software rendering, and the result is a video file of
  the right length with nothing usable in it. So capture cannot run in CI, and
  both `capture/src/record.ts` and `tourcast_capture::capture` refuse to start
  without `DISPLAY`. A display is not enough: Chromium quietly draws in software
  when it cannot reach the graphics card, so the recorder checks the renderer
  and refuses. Do not add a headless switch or relax that check.

- **Every frame is the tour as Matterport draws it.** No generated or
  interpolated picture. The one repair allowed is `tourcast straighten`, which
  moves existing pixels to mend edges the stitching left ragged.
  `walkthrough-video` lists what is allowed.

- **`tourcast-core` must stay wasm-compatible.** The browser uses its parser
  and its job types. No tokio, filesystem, clock or `uuid`: ids and timestamps
  are supplied by `tourcast-jobs`.

- **Typecheck twice.** The native build does not notice a native-only crate
  leaking into shared code. `make check` lints and typechecks both targets.

- **Recording a public tour is not permission to republish it.**
  `tourcast_core::Attestation` defaults to `PreviewOnly`, unrecognised input
  falls back to it, and it burns a watermark into the cut. If you add an output
  path, gate it on `Job::may_publish`.

## Known gaps

- **Recording breaks Matterport's Terms of Use as written.** They prohibit
  automated scripts that access or copy the service, and we found no exception
  for a tour's owner. Get permission before publishing or recording at volume.

- **One tour, on one machine.** Recording has only been run on TpHDzFKGCGi, under
  WSL2 with an NVIDIA card. The reel's buttons are found by their labels, which
  Matterport can change. Following beats has not been run since the recorder
  was rewritten. `--views` relies on link parameters (`ss`, `sr`) that Matterport
  does not document in full; how they count was worked out on that tour.

- **The voiceover and captions in `assets/` do not fit a highlights video.** They
  are timed to the built-in path.

- **`tourcast probe` has never called the live API.** Its query comes from
  Matterport's docs. Check it with `--print-query` in their console first.

- **A `Verified` camera path is weaker than it sounds.** `probe` reads the
  tour's real rooms, but it orders them by label and the beats are relative
  moves, so nothing guarantees the camera reaches each room. Watch the footage
  before publishing.

- **Tours without highlights get a guessed route,** in previews only. A video for
  publishing is refused instead, in the web app as well as `tourcast build`.
