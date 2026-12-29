---
name: rust-leptos-workspace
description: Use when adding a crate, changing features, or touching the Leptos web client. Covers the ssr/hydrate feature split, why checks run twice against two targets, and where shared code is allowed to live.
---

# Rust and Leptos workspace

## Where code may live

`tourcast-core` compiles to wasm32 and runs in the browser: plain serde data
and link parsing only. Every other library crate is server-only. `tourcast-web`
sees them through `tourcast-jobs`, under its `ssr` feature.

Job *types* are in core because the browser renders them. Reading the clock and
minting ids are native-only, so they are in `tourcast-jobs`.

## The feature split

`tourcast-web` builds twice from one source tree: `hydrate` for wasm32 in the
browser, `ssr` for Axum. A third build, `demo`, is the browser half alone, for
GitHub Pages. Never enable two, so never use `--all-features` on it.

`demo` replaces the bodies of `start_job` and `get_job` with `src/demo.rs`, which
keeps one job in the browser and plays a sample clip as its video. Checks on a
request belong in `api.rs`, where the server and the demo share them. Pages
serves it from a subfolder, so client-side addresses must be relative.

A `#[server]` body compiles only under `ssr`. Put server-only imports inside the
body, or behind `#[cfg(feature = "ssr")]`; at module level they break the wasm
build or leave an unused import in it.

`#[server]` also generates a struct named after the function in PascalCase. A
server fn called `job` would collide with `Job`, with errors that point at the
attribute. Hence `get_job`.

Effects do not run during SSR, so a timer inside one is client-only.

A closure that returns before it reads a signal never runs again. Read what
should wake it first.

"Queries overflow the depth limit" means a `view!` has grown too deep a type.
Split it into components that end in `.into_any()`.

## Versions

`leptos` and `leptos_axum` are pinned exactly and must stay on the same minor.
Their patch numbers diverge legitimately, but a minor mismatch shows up as
trait errors inside `view!`, with no hint that versions are involved. Move them
together, with `cargo-leptos`.

`Cargo.lock` is committed and `make check` passes `--locked`, so after editing
a manifest run a plain `cargo check` first.

The toolchain floats to the newest stable, as CI does. `rust-version` in
`Cargo.toml` and `msrv` in `clippy.toml` must agree. An old pin fails
confusingly: cargo before 1.85 rejects edition 2024 dependencies and names the
dependency, not the pin.
