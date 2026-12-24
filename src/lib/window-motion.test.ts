import type { Window } from "@tauri-apps/api/window";
import { afterEach, assert, expect, test, vi } from "vitest";
import { nextFrameTime } from "./frame-timing.ts";
import { listenForClose, minimize } from "./window-motion.ts";

function fixture(motion = true) {
  const end = Promise.withResolvers<void>();
  const cancel = vi.fn();
  const animate = vi.fn(() => ({ finished: end.promise, cancel }));
  vi.stubGlobal("document", {
    hidden: false,
    hasFocus: () => true,
    documentElement: { dataset: { motion: motion ? "on" : "off" } },
    querySelector: () => ({ animate }),
  });
  const unlisten = vi.fn();
  const native = {
    minimize: vi.fn(),
    onCloseRequested: vi.fn().mockResolvedValue(unlisten),
  };
  return { end, cancel, animate, native, unlisten, window: native as unknown as Window };
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("frame pacing caps fast displays without accelerating the background", () => {
  function count(interval: number) {
    let count = 0;
    let due = 0;
    for (let frame = 0; frame < 240; frame++) {
      const next = nextFrameTime((frame * 1000) / 240, due, interval);
      if (next !== null) {
        due = next;
        count++;
      }
    }
    return count;
  }
  expect(count(0)).toBe(120);
  expect(count(1000 / 30)).toBe(30);
  expect(nextFrameTime(1000, 40, 20)).toBe(1020);
});

test("a double click minimizes once and resets the surface for restore", async () => {
  const f = fixture();
  const first = minimize(f.window);
  await minimize(f.window);
  expect(f.animate).toHaveBeenCalledOnce();
  expect(f.native.minimize).not.toHaveBeenCalled();
  f.end.resolve();
  await first;
  expect(f.native.minimize).toHaveBeenCalledOnce();
  expect(f.cancel).toHaveBeenCalledOnce();
});

test("a failed draft write blocks closing and allows a second attempt", async () => {
  const f = fixture(false);
  const saving = Promise.withResolvers<boolean>();
  const check = vi.fn().mockReturnValueOnce(saving.promise).mockResolvedValueOnce(true);
  const stop = listenForClose(f.window, check);
  const close = f.native.onCloseRequested.mock.calls[0]?.[0];
  assert.isDefined(close);
  const preventDefault = vi.fn();
  const first = close({ preventDefault });
  await close({ preventDefault });
  expect(preventDefault).toHaveBeenCalledOnce();
  expect(check).toHaveBeenCalledOnce();
  saving.resolve(false);
  await first;
  expect(preventDefault).toHaveBeenCalledTimes(2);
  await close({ preventDefault });
  expect(check).toHaveBeenCalledTimes(2);
  expect(preventDefault).toHaveBeenCalledTimes(2);
  stop();
});

test("reduced motion goes straight to the OS", async () => {
  const f = fixture(false);
  await minimize(f.window);
  expect(f.native.minimize).toHaveBeenCalledOnce();
  expect(f.animate).not.toHaveBeenCalled();
});

test("a suspended compositor cannot leave the native close request pending", async () => {
  vi.useFakeTimers();
  const f = fixture();
  const stop = listenForClose(f.window);
  const close = f.native.onCloseRequested.mock.calls[0]?.[0];
  assert.isDefined(close);
  const preventDefault = vi.fn();
  const closing = close({ preventDefault });
  await close({ preventDefault });
  expect(preventDefault).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(220);
  await closing;
  stop();
  await vi.runAllTimersAsync();
  expect(f.unlisten).toHaveBeenCalledOnce();
  expect(f.cancel).toHaveBeenCalledOnce();
});
