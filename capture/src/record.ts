/**
 * Playwright sidecar. Takes a CaptureRequest as JSON after `--request`, films
 * the Matterport Showcase, and prints a CaptureResult as JSON on the last line
 * of stdout. The types mirror `crates/tourcast-capture`.
 *
 * Every frame is the tour as Matterport draws it. Nothing is generated,
 * interpolated or retouched.
 */
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import type { CDPSession, Locator, Page } from "playwright";
import { launch, Refusal, requireGraphicsCard } from "./browser.js";
import { installClock } from "./clock.js";

type Beat =
  | { kind: "hold"; seconds: number }
  | { kind: "advance"; seconds: number }
  | { kind: "rotate"; seconds: number; clockwise: boolean };

type Route =
  /** The stops the tour's owner chose. `only` keeps some, counting from 1. */
  { kind: "highlights"; only: number[] } | { kind: "beats"; beats: Beat[] };

interface CaptureRequest {
  url: string;
  width: number;
  height: number;
  out_dir: string;
  route: Route;
}

interface CaptureResult {
  video_path: string;
  duration_seconds: number;
}

const FPS = 30;
const FRAME_MS = 1000 / FPS;
/** Matterport fades between stops. Leaving the fades out gives clean cuts. */
const FADE_IN_FRAMES = 12;
/** The camera stops this long before the pan is due to end, then fades out. */
const SETTLE_FRAMES = 6;
/** A tour with more to say than this has lost its viewer, or its place. */
const LONGEST_SECONDS = 300;

const LOGO = 'img[alt="Matterport logo"]';
/** Hides the player's controls. Matterport's own mark is not ours to remove. */
const HIDE_CONTROLS = `body :not(canvas, :has(canvas), ${LOGO}, :has(${LOGO})) {
  opacity: 0 !important;
}`;

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms));

/** Writes frames to a video file, one at a time and in order. */
class Film {
  readonly path: string;
  private frames = 0;
  private readonly encoder;
  private readonly finished: Promise<unknown[]>;
  private complaint = "";

  constructor(
    private readonly cdp: CDPSession,
    outDir: string,
  ) {
    this.path = join(outDir, `footage-${String(Date.now())}.mp4`);
    // The tags keep the colours as they were on screen.
    const colour =
      "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=" +
      "color_primaries=bt709:color_trc=bt709:colorspace=bt709";
    this.encoder = spawn(
      "ffmpeg",
      `-v error -y -f image2pipe -framerate ${String(FPS)} -c:v mjpeg -i - -vf ${colour} -c:v libx264 -preset fast -crf 12`
        .split(" ")
        .concat(this.path),
      { stdio: ["pipe", "ignore", "pipe"] },
    );
    this.encoder.stderr.on("data", (text) => (this.complaint += String(text)));
    this.encoder.stdin.on("error", () => undefined);
    this.finished = once(this.encoder, "close");
  }

  get seconds(): number {
    return this.frames / FPS;
  }

  /** The frame on screen now. */
  async look(): Promise<Buffer> {
    const { data } = await this.cdp.send("Page.captureScreenshot", {
      format: "jpeg",
      quality: 96,
    });
    return Buffer.from(data, "base64");
  }

  async keep(frame: Buffer): Promise<void> {
    if (!this.encoder.stdin.write(frame)) {
      await Promise.race([once(this.encoder.stdin, "drain"), this.finished]);
    }
    this.frames++;
  }

  async finish(): Promise<void> {
    this.encoder.stdin.end();
    const [code] = await this.finished;
    if (code !== 0) throw new Error(`ffmpeg failed: ${this.complaint}`);
  }
}

const step = (page: Page, ms = FRAME_MS): Promise<void> =>
  page.evaluate((t) => window.tourcastClock.step(t), ms);

/** Counts downloads, so we can wait for a room's photos to sharpen. */
function watchDownloads(page: Page): () => Promise<void> {
  const open = new Set<unknown>();
  let changed = Date.now();
  page.on("request", (r) => {
    open.add(r);
    changed = Date.now();
  });
  for (const event of ["requestfinished", "requestfailed"] as const) {
    page.on(event as "requestfinished", (r) => {
      open.delete(r);
      changed = Date.now();
    });
  }
  return async () => {
    const started = Date.now();
    // The tour only uploads photos while it draws, so keep it just moving.
    while (Date.now() - started < 8000) {
      await step(page, 1);
      await sleep(50);
      const quiet = Date.now() - Math.max(changed, started);
      if ((open.size === 0 && quiet > 800) || quiet > 2500) return;
    }
  };
}

async function filmBeats(
  page: Page,
  film: Film,
  beats: Beat[],
  settle: () => Promise<void>,
): Promise<void> {
  const roll = async (seconds: number): Promise<void> => {
    for (let i = 0; i < Math.round(seconds * FPS); i++) {
      await step(page);
      await film.keep(await film.look());
    }
  };
  await page.evaluate(() => {
    window.tourcastClock.freeze();
  });
  await settle();
  for (const beat of beats) {
    if (beat.kind === "rotate") {
      const key = beat.clockwise ? "ArrowRight" : "ArrowLeft";
      await page.keyboard.down(key);
      await roll(beat.seconds);
      await page.keyboard.up(key);
      await roll(0.6);
    } else {
      if (beat.kind === "advance") await page.keyboard.press("ArrowUp");
      await roll(beat.seconds);
    }
  }
}

interface Stop {
  /** Counting from 1. */
  number: number;
  /** How long its pan lasts, as the player states it. */
  frames: number;
}

/** The stop that is playing, or null once the reel has ended. */
const currentStop = async (page: Page): Promise<Stop | null> => {
  const playing = await page.evaluate(() => {
    if (!document.querySelector('button[aria-label="Pause"]')) return null;
    const bars = [
      ...document.querySelectorAll<HTMLElement>(".story-tour-progress-bar"),
    ];
    const started = bars.filter((bar) => !bar.style.transform.includes("(0)"));
    const bar = started.at(-1);
    if (bar === undefined) return null;
    const lasts = bar.style.transitionDuration;
    return {
      number: started.length,
      ms: parseFloat(lasts) * (lasts.endsWith("ms") ? 1 : 1000),
    };
  });
  if (playing === null) return null;
  return { number: playing.number, frames: playing.ms / FRAME_MS };
};

/** The player ignores clicks while it is still moving, so check and repeat. */
async function startReel(page: Page, play: Locator): Promise<void> {
  const pause = page.locator('button[aria-label="Pause"]');
  for (let attempt = 1; attempt <= 6; attempt++) {
    if ((await play.count()) > 0) await play.click({ force: true });
    // Look before every frame: the pan is timed from the moment it starts, and
    // that can be well after the click.
    for (let i = 0; i < FPS; i++) {
      if ((await pause.count()) > 0) return;
      await step(page);
    }
    console.error(`the reel ignored Play (try ${String(attempt)})`);
  }
  throw new Error("the tour's highlights did not start playing");
}

async function filmHighlights(
  page: Page,
  film: Film,
  only: number[],
  settle: () => Promise<void>,
): Promise<void> {
  const next = page.locator('button[aria-label="Next"]');
  const play = page.locator('button[aria-label="Play"]');
  if ((await next.count()) === 0 || (await play.count()) === 0) {
    throw new Refusal(3, "this tour has no highlights to follow");
  }
  // Play does nothing until the reel has been stepped onto once.
  await next.click({ force: true });
  await sleep(3000);
  await page.evaluate(() => {
    window.tourcastClock.freeze();
  });
  await startReel(page, play);
  await page.mouse.move(0, 0);

  const last = Math.max(...only);
  let stop: Stop | undefined;
  let frame = 0;
  let idle = 0;
  while (film.seconds < LONGEST_SECONDS && idle < 10 * FPS) {
    await step(page);
    const now = await currentStop(page);
    if (now === null) {
      if (stop !== undefined) return;
      idle++;
      continue;
    }
    if (now.number !== stop?.number) {
      if (only.length > 0 && now.number > last) return;
      if (!(now.frames > 0)) {
        throw new Error("the player did not say how long this stop lasts");
      }
      stop = now;
      frame = 0;
      await settle();
    }
    frame++;
    const wanted = only.length === 0 || only.includes(stop.number);
    const panning =
      frame > FADE_IN_FRAMES && frame <= stop.frames - SETTLE_FRAMES;
    if (wanted && panning) await film.keep(await film.look());
  }
  if (stop === undefined) {
    throw new Error("the tour's highlights never reached a stop");
  }
}

function parseRequest(argv: string[]): CaptureRequest {
  const i = argv.indexOf("--request");
  const raw = i >= 0 ? argv[i + 1] : undefined;
  if (raw === undefined) throw new Error("missing --request <json>");
  return JSON.parse(raw) as CaptureRequest;
}

/** Fail in milliseconds rather than after minutes. */
function requireDisplay(): void {
  const display = process.env.DISPLAY ?? "";
  if (display.trim() === "" && process.platform === "linux") {
    throw new Error(
      "refusing to start: DISPLAY is not set. Matterport is WebGL and needs " +
        "a display with a graphics card behind it.",
    );
  }
}

async function main(): Promise<void> {
  requireDisplay();
  const req = parseRequest(process.argv);
  await mkdir(req.out_dir, { recursive: true });

  const browser = await launch();
  try {
    const context = await browser.newContext({
      viewport: { width: req.width, height: req.height },
    });
    const page = await context.newPage();
    console.error(`drawing with ${await requireGraphicsCard(page)}`);
    await page.addInitScript(installClock);
    const settle = watchDownloads(page);

    await page.goto(req.url, { waitUntil: "load" });
    await page.addStyleTag({ content: HIDE_CONTROLS });
    // The opening flight over the house has to land before anything responds.
    await page
      .locator('button[aria-label="Menu"]')
      .waitFor({ state: "attached", timeout: 60_000 });
    await sleep(12_000);

    const film = new Film(await context.newCDPSession(page), req.out_dir);
    if (req.route.kind === "highlights") {
      await filmHighlights(page, film, req.route.only, settle);
    } else {
      await filmBeats(page, film, req.route.beats, settle);
    }
    await film.finish();
    if (film.seconds === 0) throw new Error("nothing was filmed");

    const result: CaptureResult = {
      video_path: film.path,
      duration_seconds: film.seconds,
    };
    console.log(JSON.stringify(result));
  } finally {
    await browser.close();
  }
}

main().catch((error: unknown) => {
  console.error(error);
  process.exit(error instanceof Refusal ? error.exitCode : 1);
});
