# tourcast

Turn a Matterport walkthrough into social-ready video: captured footage,
Typst-rendered cards, assembled with ffmpeg.

## Status

Early. The workspace builds, `make check` is green, and the domain logic and job
queue are implemented and tested. The pieces that need a GPU, a display, or
external binaries — real capture, Typst rendering, ffmpeg assembly — are wired
up but not yet exercised end to end. See "Known gaps" in [CLAUDE.md](CLAUDE.md).

## Layout

| Path | What |
| --- | --- |
| `crates/tourcast-core` | Shared domain types and Matterport link parsing. Compiles to wasm. |
| `crates/tourcast-capture` | Drives the headed Playwright sidecar. |
| `crates/tourcast-cards` | Renders Typst templates to transparent PNG overlays. |
| `crates/tourcast-render` | Assembles footage and overlays with ffmpeg. |
| `crates/tourcast-jobs` | Async job queue with status persisted to disk. |
| `crates/tourcast-web` | Leptos front end and axum server. |
| `capture/` | The Playwright sidecar (Node, ESM). |
| `cards/templates/` | Typst card templates. |

## Requirements

- Rust stable with the `wasm32-unknown-unknown` target
- Node 20+
- `typst` on `PATH` (card rendering)
- `ffmpeg` on `PATH` (assembly)
- A real display for capture — see below

Run `make tools` to see what is present.

## Quick start

```sh
make check           # fmt, typecheck (native + wasm), clippy, tests
make sidecar-install # npm install + playwright chromium
```

## Two things to know before you change anything

**Capture runs headed, and cannot run in CI.** Matterport is WebGL; headless
Chromium falls back to SwiftShader and the footage is unusable. The sidecar
refuses to start without a display. This is deliberate and not configurable.

**A publicly viewable Matterport tour is not licensed for commercial
republication.** Viewing a space and republishing its footage are different
acts. tourcast models this: every job carries a rights attestation, the default
is preview-only, and preview renders are watermarked. If you add an export path,
gate it on `Job::may_publish`.

Both are expanded in [CLAUDE.md](CLAUDE.md).

## Licence

MIT. See [LICENSE](LICENSE). The licence covers this software, not the tours you
point it at.
