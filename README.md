# Tourcast

Turn a Matterport link into social media content: a captured walkthrough,
branded cards, and cuts sized for landscape, vertical, and square.

Recording has not yet been run against a real tour. See the known gaps in
[CLAUDE.md](CLAUDE.md).

## Getting started

```bash
make tools          # toolchain, typst, npm deps, chromium
make tools-report   # what is actually present; ffmpeg is yours to install
make check          # format, lint, typecheck, test
make smoke          # render and assemble with real typst and ffmpeg
make dev            # the web app, with hot reload
make demo           # the web app without its server, as published at
                    # https://athola.github.io/tourcast/

cargo run -p tourcast-cli -- --help
```

Recording needs a display with a GPU behind it. Nothing else does.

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

A capture takes minutes, so the web app queues a job, returns an id, and polls
for status. The job is in the address, so the page can be closed and reopened,
and the finished video plays and downloads there.

Playwright drives the browser because it records video and handles GPU-backed
pages out of the box, which the Rust options do not. It runs as a Node process
that takes a JSON request and prints a JSON result.

## Rights

A publicly viewable tour is not licensed for commercial republication. Every
cut is a watermarked preview unless you say on what basis you are publishing:

```bash
tourcast build <link> --listing listing.json --rights owner
tourcast build <link> --listing listing.json \
  --rights licensed --licensor "..." --agreement "..."
```

A publishable cut also needs a camera path verified for that tour (see
`tourcast probe --help`), or `--allow-unverified-path`.

For tours you do not own, get written permission first.

## Licence

MIT. See [LICENSE](LICENSE). It covers this software, not the tours you point
it at.
