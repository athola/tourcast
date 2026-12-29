/**
 * Puts the page's clock in our hands, so each frame of the video is drawn at
 * exactly the right moment however long it takes to save. Recording in real
 * time drops frames, and the camera stutters.
 *
 * Runs inside the page, before its own scripts. Until `freeze`, time passes as
 * usual, so the tour loads normally.
 */
export interface FrameClock {
  freeze(): void;
  /** Move time on, run what falls due, and wait for the frame to be drawn. */
  step(milliseconds: number): Promise<void>;
}

declare global {
  interface Window {
    tourcastClock: FrameClock;
  }
}

export function installClock(): void {
  interface Timer {
    due: number;
    every: number | undefined;
    run: () => void;
  }

  const RealDate = Date;
  const realNow = performance.now.bind(performance);
  const realFrame = window.requestAnimationFrame.bind(window);
  const realCancelFrame = window.cancelAnimationFrame.bind(window);
  const realTimeout = window.setTimeout.bind(window);
  const realClear = window.clearTimeout.bind(window);

  let frozen = false;
  let now = 0;
  const epoch = RealDate.now() - realNow();
  const read = (): number => (frozen ? now : realNow());

  // Everything waiting, by id. `real` holds the browser's own id until frozen.
  let nextId = 1;
  const timers = new Map<number, Timer>();
  const frames = new Map<number, FrameRequestCallback>();
  const real = new Map<number, number>();

  performance.now = read;
  const FakeDate = new Proxy(RealDate, {
    construct: (target, args: unknown[], newTarget) =>
      Reflect.construct(
        target,
        args.length > 0 ? args : [Math.round(epoch + read())],
        newTarget,
      ) as object,
    apply: () => new FakeDate().toString(),
    get: (target, key, receiver) =>
      key === "now"
        ? () => Math.round(epoch + read())
        : (Reflect.get(target, key, receiver) as unknown),
  });
  window.Date = FakeDate;

  const armTimer = (id: number, timer: Timer): void => {
    real.set(
      id,
      realTimeout(
        () => {
          if (!frozen) fire(id, timer);
        },
        Math.max(0, timer.due - realNow()),
      ),
    );
  };
  const fire = (id: number, timer: Timer): void => {
    if (timer.every === undefined) {
      timers.delete(id);
      real.delete(id);
    } else {
      timer.due += Math.max(timer.every, 1);
      if (!frozen) armTimer(id, timer);
    }
    timer.run();
  };
  const addTimer = (
    handler: TimerHandler,
    delay: number,
    repeat: boolean,
    args: unknown[],
  ): number => {
    const id = nextId++;
    // Never zero once frozen: a timer that sets itself again would hold time still.
    const wait = Math.max(frozen ? 1 : 0, Number(delay) || 0);
    const run =
      typeof handler === "function"
        ? () => void (handler as (...a: unknown[]) => unknown)(...args)
        : () => undefined;
    const timer = { due: read() + wait, every: repeat ? wait : undefined, run };
    timers.set(id, timer);
    if (!frozen) armTimer(id, timer);
    return id;
  };
  const clear = (id?: number): void => {
    if (id === undefined) return;
    timers.delete(id);
    realClear(real.get(id));
    real.delete(id);
  };

  window.setTimeout = ((f: TimerHandler, ms = 0, ...a: unknown[]) =>
    addTimer(f, ms, false, a)) as typeof window.setTimeout;
  window.setInterval = ((f: TimerHandler, ms = 0, ...a: unknown[]) =>
    addTimer(f, ms, true, a)) as typeof window.setInterval;
  window.clearTimeout = clear as typeof window.clearTimeout;
  window.clearInterval = clear as typeof window.clearInterval;

  const armFrame = (id: number, callback: FrameRequestCallback): void => {
    real.set(
      id,
      realFrame((time) => {
        if (frozen) return;
        frames.delete(id);
        real.delete(id);
        callback(time);
      }),
    );
  };
  window.requestAnimationFrame = (callback) => {
    const id = nextId++;
    frames.set(id, callback);
    if (!frozen) armFrame(id, callback);
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    frames.delete(id);
    const pending = real.get(id);
    if (pending !== undefined) realCancelFrame(pending);
    real.delete(id);
  };

  // One callback throwing must not stop the rest, as in a browser.
  const guard = (run: () => void): void => {
    try {
      run();
    } catch (error) {
      console.error(error);
    }
  };

  window.tourcastClock = {
    freeze() {
      now = realNow();
      frozen = true;
    },
    step(milliseconds) {
      const target = now + milliseconds;
      for (;;) {
        const next = [...timers]
          .filter(([, timer]) => timer.due <= target)
          .sort(([, a], [, b]) => a.due - b.due)[0];
        if (next === undefined) break;
        now = Math.max(now, next[1].due);
        guard(() => {
          fire(...next);
        });
      }
      now = target;
      const drawing = [...frames.values()];
      frames.clear();
      for (const callback of drawing) {
        guard(() => {
          callback(now);
        });
      }
      return new Promise((resolve) => {
        realFrame(() => {
          resolve();
        });
      });
    },
  };
}
