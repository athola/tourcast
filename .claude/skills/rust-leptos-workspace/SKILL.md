---
name: rust-leptos-workspace
description: Use when adding a crate, changing features, or touching the Leptos web client. Covers the ssr/hydrate feature split, why checks run twice against two targets, and where shared code is allowed to live.
---

# Rust and Leptos workspace

## Crate layout

- `tourcast-core` — domain types, link parsing, and job status types. **No
  I/O, no tokio, no clock, no `uuid`.** It compiles to wasm32, which is what
  lets the browser validate links with the same parser the CLI uses *and*
  render job status without pulling in the server stack. Adding a
  native-only dependency here breaks the web client.
- `tourcast-jobs` — the async job queue. Server-only: tokio, filesystem,
  and id generation (`JobIdExt::generate`) live here, on the far side of the
  wasm boundary from the types they operate on.
- `tourcast-capture` — spawns the Playwright sidecar.
- `tourcast-render` — spawns the Typst CLI.
- `tourcast-video` — spawns ffmpeg.
- `tourcast-cli` — the `tourcast` binary.
- `tourcast-web` — Leptos client and Axum server.

The three spawning crates and `tourcast-jobs` are server-only. They appear in
`tourcast-web` under the `ssr` feature and must never leak into `hydrate`.

### Why job types live in core and not in jobs

The browser renders job status, so the *types* must cross the wasm boundary;
the *queue* must not. So `JobId`, `Phase`, `JobStatus` and `Job` are in
`tourcast-core` as plain serde data, while `tourcast-jobs` owns everything
native: reading the clock (`now_millis`) and minting ids. `JobId`
deliberately has no `generate()` in core — v4 UUIDs need a getrandom backend
that does not exist on wasm32-unknown-unknown.

## The feature split

`tourcast-web` builds twice from one source tree:

- `hydrate` → wasm32-unknown-unknown, runs in the browser.
- `ssr` → native, runs in Axum.

Anything inside `#[server]` compiles server-side only; its body is replaced
by a network call in the wasm build. This is why `start_job` can call
tokio-dependent crates while the same file compiles to wasm.

Guard server-only imports with `#[cfg(feature = "ssr")]`. A bare `use
tokio::...` at module top level will break the wasm build even if the
function using it is inside `#[server]`.

## Why typecheck runs twice

`make typecheck-rust` checks native targets. `make typecheck-wasm` checks
`tourcast-web` against wasm32 with `--features hydrate`. A change can pass
one and fail the other — usually by pulling a native-only crate into shared
code. Run both before pushing; CI does.

## Version pinning

Leptos, `leptos_axum`, and `leptos_router` must be the same minor version.
Mismatches produce trait errors that read as unrelated. `cargo-leptos` also
tracks the Leptos version fairly closely.

The versions in the workspace `Cargo.toml` were written without a resolver
available and have not been verified against a real build. Resolve and pin
them before treating this workspace as buildable.


## Dependency versions

Pinned, with `Cargo.lock` committed; `make check` passes `--locked`. Resolve
with `cargo add <crate> --dry-run`, which prints the version without editing
anything.

`leptos`, `leptos_axum` and `leptos_router` are pinned exactly (`=0.8.x`) and
must stay on the same minor. They release independently so their patch
numbers diverge legitimately, but a minor mismatch does not produce a version
error — it produces trait-resolution failures from inside the `view!` macro,
naming `IntoView` or `Render` bounds, with no hint that versioning is
involved. Move all three together.

## The toolchain floats to newest stable, deliberately

`rust-toolchain.toml` says `channel = "stable"`, and CI uses
`dtolnay/rust-toolchain@stable`, so local and CI cannot drift apart.

Three places state a version and must agree: `channel` here,
`rust-version` in the workspace `Cargo.toml`, and `msrv` in `clippy.toml`.
The last two declare what is actually built and tested. Do not set them below
what you exercise — clippy suppresses lints whose suggested API postdates the
`msrv`, so an understated MSRV quietly buys you weaker linting in exchange
for a compatibility claim nothing verifies.

It was pinned to `1.82`. That cannot build the current dependency graph:
cargo 1.82 rejects any transitive crate published with edition 2024, and the
first one it hits is `idna_adapter` via `url`. The error names that crate, so
it reads as a broken dependency rather than a stale pin. If you re-pin a
version, verify a clean `cargo check` from an empty target dir first.

## Edition 2024

All crates inherit `edition = "2024"` from the workspace, and `rustfmt.toml`
matches. Edition 2024 needs rustc 1.85+, well under the declared MSRV.

Migrate with `cargo fix --edition`, and run it for **every** feature and
target combination — the workspace, `tourcast-web` under `ssr`, and
`tourcast-web` under `hydrate` on wasm32. A single `cargo fix` misses code
that only compiles under the other feature.

The change most likely to bite here is drop order. Edition 2024 drops
temporaries in a `while let` scrutinee earlier than 2021 did, and
`cargo fix` will not rewrite that for you — it only warns. `FileStore::
load_all` originally read a directory entry through a long `while let ...
.await.map_err(...)?` chain, which put a `DirEntry` and five unnamed
temporaries under the new rule. It is now a `loop` with the read pulled into
a `match`. Nothing depended on the old order, but a shape with nothing to
reason about is easier to keep correct than one that needs the reasoning
redone on every edit.

## `#[server]` name collisions

`#[server]` generates a struct from the function name in PascalCase. A server
fn named `job_status` generates `JobStatus`, which collides with the domain
type and produces a pile of E0255/E0117/E0560 errors all pointing at the
attribute rather than at the name. The status endpoint is therefore
`job_progress`, with an explicit `#[server(JobProgressQuery)]`.

## Lint both targets

`make lint-rust` runs clippy natively *and* against wasm32 with
`-D warnings`. `typecheck-wasm` is a plain `cargo check`, so a warning that
only appears under `hydrate` — an import used solely inside a `#[server]`
body, say — would otherwise be gated by nothing.

## Never use `--all-features` on `tourcast-web`

It enables `ssr` and `hydrate` simultaneously, which is the classic Leptos
misconfiguration. `make check` excludes the web crate from the workspace-wide
commands and checks it under each feature separately. Keep it that way.
