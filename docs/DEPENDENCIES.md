# Dependency versions

Versions in the workspace `Cargo.toml` were resolved against crates.io rather
than written from memory, and `Cargo.lock` is committed.

## Re-resolving

To find the current version of a crate without editing anything:

```sh
cargo add <crate> --dry-run
```

The output line reads `Adding <crate> vX.Y.Z to dependencies`. That is the
latest version compatible with the rest of the graph.

## The leptos family

`leptos`, `leptos_axum`, `leptos_router` and `leptos_meta` are pinned with `=`
rather than a caret:

```toml
leptos = "=0.8.20"
leptos_axum = "=0.8.10"
leptos_router = "=0.8.15"
leptos_meta = "=0.8.6"
```

They release independently and their patch numbers diverge, but they must stay
on the same **minor**. When they do not, the failure is not a version error —
it is a wall of trait-resolution errors from inside the `view!` macro, pointing
at `IntoView`, `Render` or `AddAnyAttr` bounds that look unrelated to
versioning. Exact pins make that impossible to hit by accident.

When upgrading, move all four together and re-run:

```sh
make typecheck-rust
make typecheck-wasm
```

## Why `make check` typechecks twice

`typecheck-rust` and `typecheck-wasm` disagree exactly when a native-only crate
leaks into `tourcast-core`, which the browser compiles. A worked example:
adding `uuid = { workspace = true, features = ["v4"] }` to core builds fine
natively and fails on wasm with

```
error: to use `uuid` on `wasm32-unknown-unknown`, specify a source of randomness
using one of the `js`, `rng-getrandom`, or `rng-rand` features
```

This is why job IDs are minted in `tourcast-jobs` and passed into core as
strings, and why timestamps are `i64` rather than a datetime type.
