# Tourcast

Turn a Matterport link into social media content: a captured walkthrough,
branded cards, and cuts sized for landscape, vertical, and square.

Recording has been run on one real tour. Matterport's terms prohibit automated
recording, so read the known gaps in [CLAUDE.md](CLAUDE.md) first.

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

The camera follows the highlight reel the tour's owner made. Playwright drives
the browser, and the recorder stops the page's clock and draws one frame at a
time, so the motion is smooth however slow the machine. Nothing in the picture
is generated or interpolated. Where Matterport's stitching leaves a counter or
fan blade ragged, or a piece of one out of line, `tourcast straighten` puts it
back using the picture beside it; you list what to mend. It runs as a Node process that takes a JSON
request and prints a JSON result.

## Rights

A publicly viewable tour is not licensed for commercial republication. Every
cut is a watermarked preview unless you say on what basis you are publishing:

```bash
tourcast build <link> --listing listing.json --rights owner
tourcast build <link> --listing listing.json \
  --rights licensed --licensor "..." --agreement "..."
```

A publishable cut follows the tour's highlights, or views you list for that
tour with `--views`. If it has none, pass a camera
path verified for that tour (see `tourcast probe --help`), or accept a guess
with `--allow-unverified-path`.

For tours you do not own, get written permission first.

## Licence

MIT. See [LICENSE](LICENSE). It covers this software, not the tours you point
it at.
