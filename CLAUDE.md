# Tourcast

Ingests a Matterport link and produces social-ready video: captured
walkthrough footage, Typst-rendered cards, assembled with ffmpeg.

## Before you start

Read the skill that covers what you are touching. They are in
`.claude/skills/`:

- `matterport-capture` — link ingest, Showcase URL parameters, camera paths
- `typst-cards` — anything under `typst/`, the render data contract
- `rust-leptos-workspace` — crates, features, the ssr/hydrate split
- `webapp-testing` — driving Playwright (vendored from anthropics/skills)
- `frontend-design`, `brand-guidelines` — visual work (vendored)

## Commands

`make help` lists everything. The ones that matter:

- `make check` — what CI runs: format, lint, typecheck, test
- `make dev` — Leptos with hot reload
- `make tools` — install the toolchain
- `make tools-report` — which external binaries are actually present
- `make capture-smoke` — a real capture. Needs a display. Never in CI.

## Hard constraints

- **The capture sidecar must run headed.** Matterport is WebGL; headless
  falls back to software rendering and the footage is unusable. This also
  means capture cannot run in CI.

  Enforced in two places, both of which fail fast rather than degrade:
  `capture/src/record.ts` hard-codes `headless: false` and throws when
  `DISPLAY` is unset, and `tourcast_capture::capture` returns
  `CaptureError::NoDisplay` before spawning anything. Do not add a headless
  switch — someone will flip it to make a pipeline green, and the corruption
  is silent: a video file of the right length containing nothing usable.

- **`tourcast-core` must stay wasm-compatible.** No tokio, no filesystem, no
  clock, no `uuid` (its v4 generator needs a getrandom backend on wasm). The
  browser uses its parser *and* its job-status types. Ids are minted in
  `tourcast-jobs` via `JobIdExt::generate`; timestamps are `UnixMillis`
  supplied by the caller.

- **Typecheck twice.** Native and wasm32 disagree exactly when a native-only
  crate leaks into shared code, and the native build will not warn you.
  `make typecheck-wasm` checks `tourcast-core` explicitly, not just
  `tourcast-web` — checking only the web crate would let a leak into core go
  unnoticed until the browser bundle broke.

  `make lint-rust` also runs clippy against wasm32 with `-D warnings`.
  `typecheck-wasm` is a plain `cargo check`, so without that a warning
  appearing only under `hydrate` — an import used solely inside a `#[server]`
  body, for instance — would be gated by nothing.

- **Recording a public tour is not permission to republish it.** Modelled in
  the type system, not left to this paragraph: `tourcast_core::Attestation`
  has `Owner`, `Licensed` and `PreviewOnly`; `PreviewOnly` is the `Default`
  and the restrictive option; both the web form and `tourcast build --rights`
  fall back to it for unrecognised input; and `requires_watermark()` drives a
  burned-in ffmpeg watermark on the final cut. If you add an output path,
  gate it on `Job::may_publish`.

## Dependency versions

Resolved against crates.io and pinned; `Cargo.lock` and
`capture/package-lock.json` are both committed, and `make check` passes
`--locked`.

**The leptos crates must stay on the same minor.** `leptos`, `leptos_axum`
and `leptos_router` are pinned exactly (`=0.8.x`). They release
independently so their patch numbers diverge, but a minor mismatch surfaces
as trait-resolution errors inside the `view!` macro that read as unrelated to
versioning. Move all three together, then run both typechecks.

The toolchain floats to the newest stable rather than pinning a version, which
is what CI uses too (`dtolnay/rust-toolchain@stable`), so the two cannot
drift. `rust-version` in `Cargo.toml` and `msrv` in `clippy.toml` declare the
minimum actually built and tested — keep all three consistent, because an MSRV
nobody exercises is a claim rather than a guarantee.

All crates are on `edition = "2024"`, inherited from the workspace, with
`rustfmt.toml` matching. That needs rustc 1.85+, comfortably under the
declared MSRV. Migrate with `cargo fix --edition` and run it once per feature
and target combination, not just once for the workspace.

The toolchain was pinned to 1.82, which cannot build the current dependency
graph at all:
cargo 1.82 rejects any transitive crate published with edition 2024
(`idna_adapter`, reached via `url`), and the error names that crate rather
than the pin — so it reads as a broken dependency rather than a stale
toolchain.

## Leptos API notes

`#[server]` generates a struct from the function name in PascalCase. A server
fn named `job_status` would generate `JobStatus`, colliding with the domain
type, so the status endpoint is `job_progress` with an explicit
`#[server(JobProgressQuery)]`. Name server fns so their PascalCase form does
not collide with an imported type.

Effects do not run during SSR, so the client-only polling timer in
`JobProgress` is safe inside `Effect::new`.

## Architecture

```
link ──► tourcast-core      parse + validate + job types, wasm-safe
         tourcast-jobs   ──► async queue, status persisted to disk
         tourcast-capture ──► capture/ (Playwright, headed, Node)
         tourcast-render  ──► typst CLI ──► cards as PNG
         tourcast-video   ──► ffmpeg ──► final cut
         tourcast-web        Leptos + Axum ingest UI
         tourcast-cli        `tourcast` binary
```

`tourcast-jobs` exists because a capture takes minutes, far past any request
timeout. `start_job` validates, persists a `Queued` record, spawns the work
and returns an id; the client polls `job_progress`. Status is written on
every transition, and jobs in-flight at shutdown reload as `Failed` rather
than resumed — their browser is gone, and leaving one stuck in `Capturing`
forever is worse than admitting it died.

## Known gaps

- **The default camera path is a guess.** The beat *shape* (hold, rotate,
  advance, hold) is deliberate and matches how Matterport moves. The
  ordering is not: nobody has opened the reference tour to check its room
  order. `default_walkthrough_provenance()` returns
  `Provenance::Unverified` and a test enforces it. Replace with
  `Provenance::Verified { model_id }` once someone has walked the tour.
- **The sidecar must be compiled before any capture.** It is TypeScript and
  node runs `capture/dist/record.js`, so a fresh checkout cannot capture until
  `make sidecar-build` has run. `make tools` does it; `make capture-smoke`
  depends on it; and `tourcast_capture::capture` checks for the file and
  returns `CaptureError::SidecarMissing` naming the fix, rather than letting
  it surface as a node module-resolution error.
- **The web form collects no listing facts**, so jobs submitted from the
  browser produce footage with no end card (`Job::listing` is `None`). The
  CLI's `build` takes `--listing`. Inventing listing details would be worse
  than omitting the card.
- **`typst` and `ffmpeg` are not vendored** and are absent from CI, so
  `typecheck-typst` and everything downstream of `tourcast-render` stay
  unverified there. Both paths *have* now been run by hand against real
  binaries (typst 0.15, ffmpeg 6.1 with drawtext) using a stand-in clip in
  place of a capture; `tourcast assemble` exists so that can be repeated
  without a GPU.
- **No real capture has ever run.** Everything downstream has been exercised
  with a synthetic stand-in, which validates the filter graph, the trim, the
  captions and the end-card seam, but says nothing about whether the camera
  path suits the tour. The three ⚠ lines in
  `assets/TpHDzFKGCGi.voiceover.md` are the copy that depends on that.
