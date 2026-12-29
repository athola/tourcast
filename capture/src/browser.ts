/** Starts Chrome on a real graphics card, or not at all. */
import { existsSync } from "node:fs";
import { chromium, type Browser, type Page } from "playwright";

/** An expected refusal. The Rust side tells them apart by exit code. */
export class Refusal extends Error {
  constructor(
    readonly exitCode: 3 | 4,
    message: string,
  ) {
    super(message);
  }
}

const WSL_LIBRARIES = "/usr/lib/wsl/lib";

/**
 * Under WSL, Linux reaches the Windows graphics card through Mesa's Direct3D
 * driver, which has to be asked for. Anything already set wins.
 */
function graphicsEnvironment(): Record<string, string> {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] => entry[1] !== undefined,
    ),
  );
  if (!existsSync("/dev/dxg")) return env;
  const nvidia = existsSync(`${WSL_LIBRARIES}/nvidia-smi`);
  return {
    GALLIUM_DRIVER: "d3d12",
    ...(nvidia && { MESA_D3D12_DEFAULT_ADAPTER_NAME: "NVIDIA" }),
    ...env,
    LD_LIBRARY_PATH: [WSL_LIBRARIES, env.LD_LIBRARY_PATH]
      .filter(Boolean)
      .join(":"),
  };
}

/**
 * Never headless: Matterport is WebGL, and headless Chromium falls back to
 * software rendering. The file comes out the right length with nothing usable
 * in it.
 */
export async function launch(): Promise<Browser> {
  const executablePath = process.env.TOURCAST_CHROMIUM;
  return chromium.launch({
    headless: false,
    ...(executablePath !== undefined && { executablePath }),
    env: graphicsEnvironment(),
    args: [
      "--force-device-scale-factor=1",
      "--hide-scrollbars",
      "--mute-audio",
      "--ignore-gpu-blocklist",
      ...(process.platform === "linux"
        ? ["--use-gl=angle", "--use-angle=gl"]
        : []),
    ],
  });
}

/** Having a display is not enough: headed Chrome falls back silently too. */
export async function requireGraphicsCard(page: Page): Promise<string> {
  const renderer = await page.evaluate(() => {
    const gl = document.createElement("canvas").getContext("webgl2");
    const info = gl?.getExtension("WEBGL_debug_renderer_info");
    return gl && info
      ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL))
      : "no WebGL";
  });
  if (/swiftshader|llvmpipe|softpipe|basic render|no webgl/i.test(renderer)) {
    throw new Refusal(4, `Chrome is not using a graphics card: ${renderer}`);
  }
  return renderer;
}
