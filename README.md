# Tourcast

Turn a Matterport link into social media content: a captured walkthrough,
branded cards, and cuts sized for landscape, vertical, and square.

## Status: builds, `make check` green

The workspace compiles and the Rust half of `make check` passes: format,
clippy with `-D warnings`, both typechecks, and the tests. The TypeScript
sidecar typechecks and lints.

What is *not* verified end to end: anything needing `typst`, `ffmpeg`, or a
display. Those are absent from CI by design — see "Two things to know"
below and the known gaps in [CLAUDE.md](CLAUDE.md).

Dependency versions are resolved and pinned, with `Cargo.lock` and
`capture/package-lock.json` committed. The toolchain floats to the newest
stable, matching CI; it was pinned to 1.82, which cannot build the current
dependency graph at all.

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

A capture takes minutes, far past any request timeout, so ingest is
asynchronous: `start_job` persists a queued record and returns an id, and the
client polls for status. `tourcast-jobs` owns that; the status types live in
`tourcast-core` so the browser can render them without pulling in tokio.

Playwright drives the browser rather than a Rust CDP crate because
Playwright gives video recording and GPU-page handling out of the box. The
seam is a JSON contract over stdout, and the sidecar is typechecked in CI.

Typst runs as a CLI subprocess rather than as a library because the
embedding API churns between releases and pulls the compiler into the
build. One process spawn per card is not a bottleneck.

## Getting started

```bash
make tools          # toolchain, cargo-leptos, typst, npm deps, chromium
make tools-report   # which external binaries are actually present
make check          # format, lint, typecheck (native + wasm), test

cargo run -p tourcast-cli -- inspect "https://my.matterport.com/show/?m=TpHDzFKGCGi"
```

## Two things to know before changing anything

**Capture runs headed and cannot run in CI.** Matterport is WebGL; headless
Chromium falls back to SwiftShader and the footage is unusable. Both the
sidecar and the Rust wrapper refuse to start without a display, deliberately
and without an override. `make check` never invokes capture; `make
capture-smoke` does, and needs a display.

**Typecheck twice.** `make check` runs both, because native and wasm32
disagree exactly when a native-only crate leaks into `tourcast-core`.

## Rights

A publicly viewable Matterport tour is not licensed for commercial
republication. Being able to view a space and being allowed to cut its
footage into marketing content are different things, and only the second
needs permission from the operator.

This is enforced rather than requested. Every job carries a
`tourcast_core::Attestation` — `Owner`, `Licensed`, or `PreviewOnly`.
`PreviewOnly` is the default and the restrictive option; both the web form
and `tourcast build --rights` fall back to it rather than to a permissive
one, and it burns a watermark into the final cut so an unlicensed version
cannot be mistaken for a publishable one after it leaves the pipeline.

For tours you do not own, get written permission before shipping content
built from them, and record it with `--rights licensed --licensor ...
--agreement ...`.

## Licence

MIT. See [LICENSE](LICENSE). The licence covers this software, not the tours
you point it at.
