#!/usr/bin/env node
// Headed Playwright sidecar for tourcast.
//
// Reads a JSON CaptureRequest on argv, walks a Matterport space, records the
// walkthrough, and writes newline-delimited JSON progress events to stdout.
//
// HARD CONSTRAINT: this runs headed. Matterport is WebGL; headless Chromium
// falls back to SwiftShader and the footage is unusable. There is deliberately
// no headless option -- see capture/README.md.

import { chromium } from 'playwright';
import { mkdir, rename, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import process from 'node:process';

/** Emit one progress event as a JSON line on stdout. */
function emit(event) {
  process.stdout.write(`${JSON.stringify(event)}\n`);
}

/** Fail with a message on stderr and a non-zero exit code. */
function die(message) {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

function parseArgs(argv) {
  const args = { headed: false, request: null };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--headed') args.headed = true;
    else if (argv[i] === '--request') {
      args.request = argv[i + 1];
      i += 1;
    }
  }
  return args;
}

/**
 * Refuse to run without a display.
 *
 * Checked before launching anything: a capture takes minutes, and discovering
 * halfway through that we produced a SwiftShader slideshow wastes all of it.
 */
function requireDisplay() {
  const display = process.env.DISPLAY ?? '';
  if (display.trim() === '') {
    die(
      'refusing to start: no DISPLAY is set.\n' +
        'Matterport is WebGL, and headless Chromium falls back to SwiftShader, ' +
        'which produces unusable footage.\n' +
        'Run this on a machine with a display, or under xvfb-run on a host with a GPU.',
    );
  }
}

/**
 * Wait for the tour to finish loading.
 *
 * Matterport does not expose a documented "ready" event without the Showcase
 * SDK, so this waits for the WebGL canvas to exist and then for the loading
 * overlay to disappear, with a generous timeout: a cold tour on a slow
 * connection genuinely takes tens of seconds.
 */
async function waitForTour(page) {
  emit({ event: 'loading' });

  await page.waitForSelector('canvas', { timeout: 120_000 });

  // The splash is suppressed via qs=1 in the URL, but a progress overlay can
  // still be present. Best-effort: if it never appears, move on.
  await page
    .waitForFunction(
      () => {
        const overlay = document.querySelector('[class*="loading" i], [class*="progress" i]');
        return !overlay || overlay.offsetParent === null;
      },
      { timeout: 60_000 },
    )
    .catch(() => {});

  // WebGL has drawn something by now, but the first frames are often the
  // camera settling. Give it a beat so the recording does not open on a blur.
  await page.waitForTimeout(3_000);

  emit({ event: 'ready' });
}

/**
 * Advance the camera to the next waypoint.
 *
 * Without a Matterport Showcase SDK key we cannot address sweeps by ID, so a
 * waypoint with an explicit `sweep` is not yet honoured -- we fall back to
 * keyboard navigation, which follows the tour's own ordering. This is the
 * single biggest gap in the capture path; wiring up the SDK removes it.
 */
async function moveToWaypoint(page, waypoint) {
  if (waypoint.sweep) {
    process.stderr.write(
      `waypoint "${waypoint.label}" names sweep ${waypoint.sweep}, ` +
        'but sweep addressing needs a Matterport SDK key; falling back to keyboard navigation\n',
    );
  }

  await page.keyboard.press('ArrowUp');
  await page.waitForTimeout(waypoint.dwell_ms ?? 2_000);
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.request) die('missing --request <json>');

  requireDisplay();

  let request;
  try {
    request = JSON.parse(args.request);
  } catch (error) {
    die(`could not parse --request as JSON: ${error.message}`);
  }

  const outputPath = request.output;
  const outputDir = dirname(outputPath);
  await mkdir(outputDir, { recursive: true });

  const browser = await chromium.launch({
    // Not configurable. See the module header.
    headless: false,
    args: [
      '--autoplay-policy=no-user-gesture-required',
      '--use-gl=angle',
      '--enable-gpu-rasterization',
      '--ignore-gpu-blocklist',
      // Chromium's own guard against software GL, so a misconfigured host
      // fails loudly instead of recording a SwiftShader slideshow.
      '--disable-software-rasterizer',
    ],
  });

  let context;
  try {
    context = await browser.newContext({
      viewport: { width: request.width, height: request.height },
      deviceScaleFactor: 1,
      recordVideo: {
        dir: outputDir,
        size: { width: request.width, height: request.height },
      },
    });

    const page = await context.newPage();
    await page.goto(request.url, { waitUntil: 'domcontentloaded', timeout: 120_000 });

    await waitForTour(page);

    const waypoints = request.path?.waypoints ?? [];
    for (let index = 0; index < waypoints.length; index += 1) {
      const waypoint = waypoints[index];
      emit({
        event: 'waypoint',
        index,
        total: waypoints.length,
        label: waypoint.label,
      });
      await moveToWaypoint(page, waypoint);
    }

    // Playwright only finalises the video file when the context closes.
    await context.close();
    context = null;

    // Playwright names the file itself; move it to where the caller asked.
    const written = (await readdir(outputDir)).filter((name) => name.endsWith('.webm'));
    if (written.length === 0) die('playwright produced no video file');
    await rename(join(outputDir, written[0]), outputPath);

    emit({ event: 'finished', output: outputPath });
  } finally {
    if (context) await context.close().catch(() => {});
    await browser.close().catch(() => {});
  }
}

main().catch((error) => {
  die(`capture failed: ${error.stack ?? error.message}`);
});
