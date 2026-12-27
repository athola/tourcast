# Tourcast

Ingests a Matterport link and produces social-ready video: captured
walkthrough footage, Typst-rendered cards, assembled with ffmpeg.
[README.md](README.md) has the architecture; `make help` lists the commands.

## Before you start

Read the skill in `.claude/skills/` that covers what you are touching:

- `matterport-capture` — link ingest, URL parameters, camera paths, `probe`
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
  without `DISPLAY`. Do not add a headless switch.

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

- **No real capture has ever run.** It needs a GPU behind a display; Xvfb alone
  is not enough. Everything after capture is tested against a synthetic clip.

- **`tourcast probe` has never called the live API.** Its query comes from
  Matterport's docs. Check it with `--print-query` in their console first.

- **A `Verified` camera path is weaker than it sounds.** `probe` reads the
  tour's real rooms, but it orders them by label and the beats are relative
  moves, so nothing guarantees the camera reaches each room. Watch the footage
  before publishing.

- **The web app always uses the built-in, unverified path,** and unlike
  `tourcast build` it does not refuse to make a publishable cut from it. It only
  tells the user to watch the whole video first.
