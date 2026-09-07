# CLAUDE.md

Constraints and context for working on tourcast. Read this before changing
anything; several of the rules below look arbitrary and are not.

## What this is

Ingests a Matterport link and produces social-ready video: captured walkthrough
footage, Typst-rendered cards, assembled with ffmpeg. Six Rust crates plus a
Node/Playwright sidecar.

```
crates/tourcast-core      shared domain types + parsing  (wasm-compatible)
crates/tourcast-capture   drives the headed Playwright sidecar
crates/tourcast-cards     renders Typst cards to PNG overlays
crates/tourcast-render    assembles footage + overlays with ffmpeg
crates/tourcast-jobs      async job queue with persisted status
crates/tourcast-web       Leptos front end + axum server
capture/                  the Playwright sidecar (Node, ESM)
cards/templates/          Typst card templates
```

## Hard constraints

### 1. The capture sidecar must run headed

Matterport renders through WebGL. Headless Chromium has no GPU and falls back to
SwiftShader software rasterisation, which produces footage that is unusable:
the tour stalls, renders at single-digit fps, or comes back as a black canvas.

`capture/src/capture.mjs` therefore hard-codes `headless: false` and refuses to
start when `DISPLAY` is unset. `tourcast_capture::Capturer::new` refuses for the
same reason, before spending minutes of wall-clock discovering it.

**Do not add a headless option.** It would eventually get switched on to make CI
green, and the failure mode is silent: you get a video file of the right length
containing nothing usable.

**Capture cannot run in CI.** `make check` does not invoke it. Keep it that way.
The real-capture path lives behind `make capture-smoke`, which requires a
display.

### 2. tourcast-core must stay wasm-compatible

The browser uses core's parser, so core compiles to `wasm32-unknown-unknown`.
That rules out, in core only:

- `tokio` and any async runtime
- `std::fs`, `std::process`, `std::net`
- clock reads (`SystemTime::now`) — timestamps are `i64` unix-millis supplied
  by the caller, see `UnixMillis`
- `uuid`'s v4 generator, which needs a getrandom backend feature on wasm. Job
  IDs are minted server-side in `tourcast-jobs` and passed in as strings.

### 3. Typecheck twice

```
make typecheck-rust
make typecheck-wasm
```

These disagree exactly when a native-only crate leaks into shared code, and the
native build alone will not tell you. This is not theoretical — adding
`uuid = { features = ["v4"] }` to core passes `typecheck-rust` and fails
`typecheck-wasm` with a `compile_error!` about randomness sources. Both targets
are in `make check`.

## Dependency versions

Pinned in the workspace `Cargo.toml` and resolved against crates.io, not
recalled. See `docs/DEPENDENCIES.md` for how to re-resolve them.

**The four leptos crates must stay on the same minor version.** `leptos`,
`leptos_axum`, `leptos_router` and `leptos_meta` are pinned exactly (`=0.8.x`)
for this reason. A mismatch surfaces as trait-resolution errors deep inside the
`view!` macro that read as though they have nothing to do with versioning, and
you will lose an afternoon to it. Loosen them only together.

Current: leptos 0.8.20, leptos_axum 0.8.10, leptos_router 0.8.15,
leptos_meta 0.8.6.

## Leptos API notes

Everything in `crates/tourcast-web/src/app.rs` was written against the resolved
0.8 API, verified against the crate source rather than recalled. Two things that
bite:

- `#[server]` generates a struct named after the function in PascalCase. A
  server fn called `job_status` generates `JobStatus`, which collides with the
  domain type. This is why the status server fn is `fetch_job_status`.
- Effects do not run during SSR, so the client-only polling timer in
  `JobProgress` is safe inside `Effect::new`.

## Rights: a product constraint, not a disclaimer

**A publicly viewable Matterport tour is not licensed for commercial
republication.** Being able to view a space and being allowed to cut its
footage into a marketing video are different things, and only the second needs
permission from the rights holder.

This is modelled in the type system rather than written in a README:

- `tourcast_core::rights::Attestation` has three bases: `Owner`, `Licensed`,
  and `PreviewOnly`.
- `Job` cannot be constructed without one.
- `PreviewOnly` is the `Default`, and it is the restrictive option. The web form
  falls back to it for any unrecognised input rather than to a permissive one.
- `Attestation::requires_watermark` drives the Typst watermark, so an unlicensed
  cut is visibly marked once it leaves the pipeline.

If you add an output path — export, upload, share link — gate it on
`Job::may_publish`. Do not weaken the default.

## Known gaps

These are real and currently unaddressed. Do not paper over them.

- **The default camera path is a guess.** Nobody has opened the reference tour
  to check its room order. `CameraPath::unverified_default` is deliberately
  marked `Provenance::Unverified` and deliberately does *not* name rooms; a test
  enforces that. Replace it with a `Provenance::Verified` path once someone has
  actually walked the tour.
- **Sweep addressing needs a Matterport SDK key.** Without one the sidecar
  drives the tour with keyboard navigation and follows the tour's own ordering,
  so a waypoint's `sweep` field is accepted but not honoured. This is the
  biggest gap in the capture path.
- **`typst` and `ffmpeg` are not vendored.** They must be on `PATH`. `make
  tools` reports what is present.
- **Card rendering and assembly are untested end to end**, because both need
  binaries that CI does not have. The unit tests cover the filter-graph
  construction and the error paths, not a real render.

## Running the checks

```
make check          # everything CI runs: fmt, both typechecks, clippy, tests
make tools          # which external binaries are present
make sidecar-install # npm install + playwright chromium
make capture-smoke  # real capture; needs DISPLAY. Never in CI.
```
