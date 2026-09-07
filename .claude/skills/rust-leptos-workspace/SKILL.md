---
name: rust-leptos-workspace
description: Working on the Rust workspace — dependency versions, Leptos 0.8 signal/view APIs, wasm compatibility of tourcast-core, the double typecheck, server functions, or make check failures. Use before editing Cargo.toml files or crates/tourcast-web.
---

# Rust / Leptos workspace

## Dependency versions are resolved, not recalled

Every version in the workspace `Cargo.toml` came from `cargo add --dry-run`
against crates.io. `Cargo.lock` is committed and `make check` uses `--locked`.

When you need a version, ask the registry:

```sh
cargo add <crate> --dry-run    # prints "Adding <crate> vX.Y.Z"
```

### The leptos family must share a minor version

```toml
leptos = "=0.8.20"
leptos_axum = "=0.8.10"
leptos_router = "=0.8.15"
leptos_meta = "=0.8.6"
```

Their patch numbers diverge because they release independently, but the minor
must match. Exact pins are not paranoia: when the minors drift you do not get a
version error, you get trait-resolution failures from inside the `view!` macro
mentioning `IntoView`, `Render` or `AddAnyAttr` bounds, with no hint that
versioning is involved. Upgrade all four together, then run both typechecks.

## Check the API against the source, not memory

The 0.7 → 0.8 transition moved a lot. Before using a Leptos API, read the actual
signature:

```sh
grep -rn "pub fn signal" ~/.cargo/registry/src/*/reactive_graph-*/src/signal.rs
```

What this workspace actually uses, verified:

- `signal(value) -> (ReadSignal<T>, WriteSignal<T>)` — free function
- `RwSignal::new(value)`
- `Resource::new(source, fetcher)` where `source: Fn() -> S`, `S: PartialEq + Clone + Send + Sync`
- `<Routes fallback=..>` takes `FnOnce() -> impl IntoView`
- `<Route path=path!("/") view=Component />`
- `leptos::mount::hydrate_body(App)` in the wasm entry point
- `leptos::task::spawn_local` for client-side futures

## Server function gotcha

`#[server]` generates a struct named after the function in PascalCase. A server
fn named `job_status` generates a struct `JobStatus`, which collides with the
domain type of the same name and produces a confusing pile of E0255 / E0117 /
E0560 errors pointing at the `#[server]` attribute.

This is why the status endpoint is `fetch_job_status`. Name server functions so
their PascalCase form does not collide with any imported type.

## tourcast-core must compile to wasm

The browser uses core's parser. Forbidden **in core only**:

- `tokio` or any async runtime
- `std::fs`, `std::process`, `std::net`
- clock reads — use the `UnixMillis` alias and take the time as a parameter
- `uuid` v4 — needs a getrandom backend on wasm

Job IDs are minted in `tourcast-jobs` (`now_millis`, `Uuid::new_v4`) and passed
into core as plain values. Keep it that way.

## Typecheck twice — this catches real bugs

```sh
make typecheck-rust
make typecheck-wasm
```

They disagree precisely when a native-only crate leaks into shared code, and the
native build will not warn you. Worked example: adding
`uuid = { workspace = true, features = ["v4"] }` to core passes
`typecheck-rust` and fails `typecheck-wasm` with

```
error: to use `uuid` on `wasm32-unknown-unknown`, specify a source of randomness
```

If you add a dependency to core, run both before committing.

## Feature layout for tourcast-web

- `ssr` — server: axum, leptos_axum, tokio, tourcast-jobs
- `hydrate` — browser: wasm-bindgen, console_error_panic_hook

Both are `--no-default-features`. Default features build neither, which is
intentional: a bare `cargo build -p tourcast-web` should not silently pick a
side. `main.rs` exits with a message when built without `ssr`.

## Jobs are async because captures are slow

A capture takes minutes, past any request timeout. `JobQueue::submit` validates,
persists a `Queued` record, spawns the work and returns an ID. Clients poll
`fetch_job_status`. Status is written to disk on every transition, and jobs that
were mid-flight at shutdown reload as `Failed` — their browser is gone, so
resuming them is not possible and leaving them `Capturing` forever is worse.

If you add a pipeline stage, add a `JobPhase`, update `progress()` and
`label()`, and report it through `ProgressHandle::advance` so the UI moves.

## Before committing

```sh
make check
```

That is fmt, both typechecks, clippy with `-D warnings`, and the tests. It does
not touch capture, typst or ffmpeg — none of those exist in CI.
