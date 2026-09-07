/**
 * Playwright sidecar. Reads a CaptureRequest as JSON on argv, drives the
 * Matterport Showcase, and prints a CaptureResult as JSON on the last line
 * of stdout.
 *
 * Must run headed. Matterport is WebGL and headless Chromium falls back to
 * SwiftShader, which renders at a few frames per second and produces
 * unusable footage.
 */
import { chromium, type Page } from "playwright";
import { readdir } from "node:fs/promises";
import { join } from "node:path";

type Beat =
  | { kind: "hold"; seconds: number }
  | { kind: "advance"; seconds: number }
  | { kind: "rotate"; seconds: number; clockwise: boolean };

interface CaptureRequest {
  url: string;
  width: number;
  height: number;
  out_dir: string;
  beats: Beat[];
  warmup_seconds: number;
}

interface CaptureResult {
  video_path: string;
  duration_seconds: number;
  /** Offset from the start of the recording to the first beat, in seconds. */
  beats_started_at_seconds: number;
}

const sleep = (seconds: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, seconds * 1000));

async function playBeat(page: Page, beat: Beat): Promise<void> {
  switch (beat.kind) {
    case "hold":
      await sleep(beat.seconds);
      return;
    case "advance":
      await page.keyboard.press("ArrowUp");
      await sleep(beat.seconds);
      return;
    case "rotate": {
      const key = beat.clockwise ? "ArrowRight" : "ArrowLeft";
      await page.keyboard.down(key);
      await sleep(beat.seconds);
      await page.keyboard.up(key);
      await sleep(0.6);
      return;
    }
  }
}

function parseRequest(argv: string[]): CaptureRequest {
  const i = argv.indexOf("--request");
  const raw = i >= 0 ? argv[i + 1] : undefined;
  if (raw === undefined) throw new Error("missing --request <json>");
  return JSON.parse(raw) as CaptureRequest;
}

/**
 * Refuse to run without a display.
 *
 * Checked before launching anything. Playwright will happily start on a
 * display-less host and Matterport will then render through SwiftShader, so
 * the failure is otherwise silent: a video file of the right length
 * containing unusable footage, discovered minutes later. Fail in
 * milliseconds instead.
 */
function requireDisplay(): void {
  const display = process.env.DISPLAY ?? "";
  if (display.trim() === "" && process.platform === "linux") {
    throw new Error(
      "refusing to start: DISPLAY is not set. Matterport is WebGL and headless " +
        "Chromium falls back to SwiftShader, which produces unusable footage. " +
        "Run on a machine with a display, or under xvfb-run on a GPU host.",
    );
  }
}

async function main(): Promise<void> {
  requireDisplay();
  const req = parseRequest(process.argv);

  const browser = await chromium.launch({
    headless: false,
    args: [
      "--force-device-scale-factor=1",
      "--hide-scrollbars",
      "--mute-audio",
    ],
  });

  const context = await browser.newContext({
    viewport: { width: req.width, height: req.height },
    recordVideo: {
      dir: req.out_dir,
      size: { width: req.width, height: req.height },
    },
  });

  // Playwright begins recording the moment the context exists, so this -- not
  // the start of the camera path -- is frame zero of the video file.
  // Everything between here and the first beat is page load and warmup: a
  // loading screen and a static frame, roughly half a minute of it. Assembly
  // needs to know how much to trim, and only this side can measure it.
  const recordingStarted = Date.now();

  const page = await context.newPage();
  await page.goto(req.url, { waitUntil: "load" });

  // No selector reliably signals "geometry and textures are resident", so
  // a fixed warmup is more dependable than waiting on the DOM.
  await sleep(req.warmup_seconds);

  await page.mouse.move(req.width / 2, req.height / 2);
  await page.mouse.click(req.width / 2, req.height / 2);
  await sleep(1.5);

  const started = Date.now();
  for (const beat of req.beats) {
    await playBeat(page, beat);
  }
  const elapsed = (Date.now() - started) / 1000;

  // Playwright flushes the video on context close, not before.
  await context.close();
  await browser.close();

  const files = await readdir(req.out_dir);
  const video = files.find((f) => f.endsWith(".webm"));
  if (video === undefined) throw new Error("playwright produced no video file");

  const result: CaptureResult = {
    video_path: join(req.out_dir, video),
    duration_seconds: elapsed,
    beats_started_at_seconds: (started - recordingStarted) / 1000,
  };
  console.log(JSON.stringify(result));
}

main().catch((error: unknown) => {
  console.error(error);
  process.exit(1);
});
