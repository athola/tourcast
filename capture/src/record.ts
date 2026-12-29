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
import { mkdir, writeFile } from "node:fs/promises";
import { basename, join } from "node:path";
import type { CDPSession, Locator, Page } from "playwright";
import { launch, Refusal, requireGraphicsCard } from "./browser.js";
import { installClock } from "./clock.js";

type Beat =
  | { kind: "hold"; seconds: number }
  | { kind: "advance"; seconds: number }
  | { kind: "rotate"; seconds: number; clockwise: boolean };

type Route =
  /** The stops the tour's owner chose. `only` keeps some, counting from 1. */
  | { kind: "highlights"; only: number[] }
  | { kind: "beats"; beats: Beat[] }
  | { kind: "views"; views: View[] };

/** One slow pan from one of the tour's camera positions. */
interface View {
  name: string;
  /** As `ss` counts them in a link to the tour, from 1. */
  position: number;
  /** Degrees turned right from the top of the floor plan. */
  from: number;
  to: number;
  /** Degrees above level. */
  tilt: number;
  seconds: number;
}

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
/** How much of the room the tour shows from top to bottom, in degrees. */
const VERTICAL_VIEW = 75;
/** A drag takes a few frames to catch hold, so start it before filming. */
const RUN_UP_FRAMES = 12;
/** A tour with more to say than this has lost its viewer, or its place. */
const LONGEST_SECONDS = 300;

const LOGO = 'img[alt="Matterport logo"]';
/** Hides the player's controls. Matterport's own mark is not ours to remove. */
const HIDE_CONTROLS = `body :not(canvas, :has(canvas), ${LOGO}, :has(${LOGO})) {
  opacity: 0 !important;
}
/* The title bar shades the top of the picture. */
body :has(${LOGO}), body :has(${LOGO})::before, body :has(${LOGO})::after {
  background: none !important;
}`;

/**
 * Where the player lists its features. It draws two into the picture, where no
 * stylesheet reaches: rings on the floor to walk to, first in the list, and a
 * ring under the pointer.
 */
const FEATURES = /\{Features:\{(\[\w+\.\w+\]):!0/;
const WITHOUT_RINGS = '{Features:{"features/cursor":!1,$1:!1';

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
    name = `footage-${String(Date.now())}`,
  ) {
    this.path = join(outDir, `${name}.mp4`);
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

async function hideRings(page: Page): Promise<void> {
  await page.route(/\/showcase\/[^/]+\/js\/showcase\.js$/, async (route) => {
    const response = await route.fetch().catch(() => null);
    if (response === null) return route.abort();
    const script = await response.text();
    if (!FEATURES.test(script)) {
      throw new Error("the player has changed: its rings cannot be hidden");
    }
    await route.fulfill({
      response,
      body: script.replace(FEATURES, WITHOUT_RINGS),
    });
  });
}

/** A black picture packs into far fewer bytes than the plainest wall. */
const isBlank = (frame: Buffer, req: CaptureRequest): boolean =>
  frame.length < req.width * req.height * 0.04;

async function filmView(
  page: Page,
  film: Film,
  req: CaptureRequest,
  view: View,
  settle: () => Promise<void>,
): Promise<void> {
  const radians = (degrees: number): number => (degrees * Math.PI) / 180;
  // Drags turn the camera by as much as the middle of the picture moves.
  const pixelsPerDegree =
    radians(1) * (req.height / 2 / Math.tan(radians(VERTICAL_VIEW / 2)));
  const frames = Math.round(view.seconds * FPS);
  const perFrame = (view.to - view.from) / frames;
  const start = view.from - perFrame * RUN_UP_FRAMES;
  const drag = (view.to - start) * pixelsPerDegree;
  if (Math.abs(drag) > req.width * 0.9) {
    throw new Error(`${view.name}: the pan is too wide to film in one go`);
  }
  // The tour measures its angles to the left.
  const angle = [view.tilt, -start]
    .map((degrees) => radians(degrees).toFixed(4))
    .join();
  await open(
    page,
    `${req.url}&qs=1&ss=${String(view.position)}&sr=${angle}`,
    4000,
  );
  await page.evaluate(() => {
    window.tourcastClock.freeze();
  });
  // A slow connection can leave the screen black well after the page loads.
  for (let tries = 0; isBlank(await film.look(), req); tries++) {
    if (tries === 60) throw new Error(`${view.name}: the room never loaded`);
    await sleep(500);
    await step(page);
  }
  await settle();

  // The arrow keys turn too fast to watch, by a set amount for each frame
  // however little time it covers. A drag goes exactly as far as the pointer.
  const pull = async (from: number, to: number, count: number) => {
    for (let n = 1; n <= count; n++) {
      const at = from + ((to - from) * n) / count;
      await page.mouse.move((req.width + drag) / 2 - at, req.height / 2);
      await step(page);
    }
  };
  await page.mouse.move((req.width + drag) / 2, req.height / 2);
  await page.mouse.down();
  // Look over the whole view once, so its photos are sharp before filming.
  await pull(0, drag, FPS);
  await settle();
  await pull(drag, 0, FPS);
  await settle();

  const pixels = perFrame * pixelsPerDegree;
  let last: Buffer | undefined;
  for (let frame = 1; frame <= RUN_UP_FRAMES + frames; frame++) {
    await pull(pixels * (frame - 1), pixels * frame, 1);
    if (frame <= RUN_UP_FRAMES) continue;
    const picture = await film.look();
    if (isBlank(picture, req)) {
      throw new Error(`${view.name}: the picture went blank`);
    }
    // A busy machine can miss the press, and then nothing moves.
    if (last?.equals(picture) === true) {
      throw new Error(`${view.name}: the camera did not turn`);
    }
    last = picture;
    await film.keep(picture);
  }
  await page.mouse.up();
}

/**
 * Films each view as its own clip, so a failure costs one view and not the
 * rest, then joins them.
 */
async function filmViews(
  page: Page,
  cdp: CDPSession,
  req: CaptureRequest,
  views: View[],
  settle: () => Promise<void>,
): Promise<CaptureResult> {
  const started = `footage-${String(Date.now())}`;
  await hideRings(page);
  const clips: Film[] = [];
  for (const [i, view] of views.entries()) {
    const clip = `${started}-${String(i + 1).padStart(2, "0")}-${view.name}`;
    let film = new Film(cdp, req.out_dir, clip);
    for (let tries = 1; ; tries++) {
      try {
        await filmView(page, film, req, view, settle);
        break;
      } catch (error) {
        // Close the half-made file before another takes its name.
        await film.finish().catch(() => undefined);
        if (tries === 3) throw error;
        console.error(`${view.name}: trying again after`, error);
        await page.mouse.up();
        film = new Film(cdp, req.out_dir, clip);
      }
    }
    await film.finish();
    clips.push(film);
    console.error(`filmed ${film.path}`);
  }

  const list = join(req.out_dir, `${started}.txt`);
  const joined = join(req.out_dir, `${started}.mp4`);
  await writeFile(
    list,
    clips.map((clip) => `file '${basename(clip.path)}'\n`).join(""),
  );
  const joiner = spawn(
    "ffmpeg",
    ["-v", "error", "-y", "-f", "concat", "-i", list, "-c", "copy", joined],
    { stdio: "inherit" },
  );
  const [code] = (await once(joiner, "close")) as [number | null];
  if (code !== 0) throw new Error("ffmpeg could not join the clips");
  return {
    video_path: joined,
    duration_seconds: clips.reduce((sum, clip) => sum + clip.seconds, 0),
  };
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

/** Loads the tour, then waits out its opening move. */
async function open(page: Page, url: string, opening: number): Promise<void> {
  for (let tries = 1; ; tries++) {
    try {
      await page.goto(url, { waitUntil: "domcontentloaded" });
      await page.addStyleTag({ content: HIDE_CONTROLS });
      await page
        .locator('button[aria-label="Menu"]')
        .waitFor({ state: "attached", timeout: 60_000 });
      break;
    } catch (error) {
      // A dropped connection should not cost a recording of many views.
      if (tries === 4) throw error;
      console.error(`the tour did not open (try ${String(tries)})`);
      await sleep(5000);
    }
  }
  await sleep(opening);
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

    const cdp = await context.newCDPSession(page);
    if (req.route.kind === "views") {
      const { views } = req.route;
      const result = await filmViews(page, cdp, req, views, settle);
      console.log(JSON.stringify(result));
      return;
    }

    // The flight over the house has to land before anything responds.
    await open(page, req.url, 12_000);
    const film = new Film(cdp, req.out_dir);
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
