/**
 * Playwright sidecar. Takes a CaptureRequest as JSON after `--request`, drives
 * the Matterport Showcase, and prints a CaptureResult as JSON on the last line
 * of stdout. The types mirror `crates/tourcast-capture`.
 */
import { chromium, type Page } from "playwright";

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

/** Fail in milliseconds rather than record minutes of unusable footage. */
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

  // Never headless: Matterport is WebGL, and headless Chromium falls back to
  // SwiftShader. The file comes out the right length with nothing usable in it.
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

  // Recording starts with the context, so this is frame zero of the file.
  const recordingStarted = Date.now();

  const page = await context.newPage();
  const video = page.video();
  if (video === null) throw new Error("playwright is not recording this page");
  await page.goto(req.url, { waitUntil: "load" });

  // No selector reliably signals that geometry and textures are resident.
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

  const result: CaptureResult = {
    video_path: await video.path(),
    duration_seconds: elapsed,
    beats_started_at_seconds: (started - recordingStarted) / 1000,
  };
  console.log(JSON.stringify(result));
}

main().catch((error: unknown) => {
  console.error(error);
  process.exit(1);
});
