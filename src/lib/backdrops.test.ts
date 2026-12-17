import { afterEach, expect, test, vi } from "vitest";
import { drawShader, watchBackdrop } from "./backdrops.ts";

vi.mock("./gpu", () => ({ detectGpu: () => null }));

afterEach(() => {
  vi.unstubAllGlobals();
});

function display() {
  let index = 0;
  let time = 0;
  const frames = new Map<number, FrameRequestCallback>();
  let paused = false;
  const canvas = {
    hasAttribute: (name: string) => name === "data-still" && paused,
  } as HTMLCanvasElement;
  const window = new EventTarget();
  const document = Object.assign(new EventTarget(), {
    hasFocus: () => true,
    hidden: false,
    documentElement: new EventTarget(),
  });

  function observer(target: EventTarget) {
    return class {
      constructor(private readonly callback: () => void) {}
      observe() {
        target.addEventListener("change", this.callback);
      }
      disconnect() {
        target.removeEventListener("change", this.callback);
      }
    };
  }

  const size = new EventTarget();
  vi.stubGlobal("document", document);
  vi.stubGlobal("addEventListener", window.addEventListener.bind(window));
  vi.stubGlobal("removeEventListener", window.removeEventListener.bind(window));
  vi.stubGlobal("ResizeObserver", observer(size));
  vi.stubGlobal("MutationObserver", observer(document.documentElement));
  vi.stubGlobal("requestAnimationFrame", (paint: FrameRequestCallback) => {
    frames.set(++index, paint);
    return index;
  });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => frames.delete(id));

  return {
    frames,
    canvas,
    visibility(hidden: boolean) {
      document.hidden = hidden;
      document.dispatchEvent(new Event("visibilitychange"));
    },
    pause(value: boolean) {
      paused = value;
      document.documentElement.dispatchEvent(new Event("change"));
    },
    resize: () => size.dispatchEvent(new Event("change")),
    restyle: () => document.documentElement.dispatchEvent(new Event("change")),
    tick(interval = 50) {
      time += interval;
      for (const [id, paint] of [...frames]) {
        frames.delete(id);
        paint(time);
      }
    },
  };
}

test("finishing a fade cancels only the outgoing canvas", () => {
  const view = display();
  const previous = vi.fn();
  const current = vi.fn();
  const fade = watchBackdrop(view.canvas, vi.fn(), previous);
  const close = watchBackdrop(view.canvas, vi.fn(), current);
  view.resize();
  view.tick();
  fade();
  view.tick();
  expect(previous).toHaveBeenCalledOnce();
  expect(current).toHaveBeenCalledTimes(2);
  expect(current).toHaveBeenLastCalledWith(50, false);
  close();
  view.restyle();
  view.resize();
  expect(view.frames.size).toBe(0);
});

test("a still backdrop repaints once when theme and size change together", () => {
  const view = display();
  const draw = vi.fn();
  view.pause(true);
  const close = watchBackdrop(view.canvas, vi.fn(), draw);
  view.resize();
  view.tick();
  expect(view.frames.size).toBe(0);
  view.restyle();
  view.resize();
  expect(view.frames.size).toBe(1);
  view.tick();
  expect(draw).toHaveBeenLastCalledWith(0, true);
  expect(view.frames.size).toBe(0);
  close();
});

test("a stressed webview restores full detail on pause and recovers after resuming", () => {
  const view = display();
  const draws: (number | "still")[] = [];
  let detail: number | "still" = 1;
  const close = watchBackdrop(
    view.canvas,
    (next) => {
      detail = next;
    },
    () => draws.push(detail),
  );
  view.resize();
  for (let i = 0; i < 49; i++) view.tick();
  expect(draws[0]).toBe(1);
  expect(draws.at(-1)).toBe(0.8);
  view.pause(true);
  view.tick();
  expect(draws.at(-1)).toBe("still");
  expect(view.frames.size).toBe(0);
  view.pause(false);
  view.tick();
  expect(draws.at(-1)).toBe(0.8);
  for (let i = 0; i < 380; i++) view.tick(16);
  expect(draws.at(-1)).toBe(1);
  close();
});

test("hidden windows defer a pending resize without advancing the scene", () => {
  const view = display();
  const draw = vi.fn();
  const resize = vi.fn();
  const close = watchBackdrop(view.canvas, resize, draw);
  view.resize();
  view.tick();
  view.visibility(true);
  view.resize();
  view.tick(30000);
  expect(view.frames.size).toBe(0);
  expect(resize).toHaveBeenCalledOnce();
  view.visibility(false);
  view.tick();
  expect(resize).toHaveBeenCalledTimes(2);
  expect(draw).toHaveBeenLastCalledWith(0, false);
  close();
});

test("an unavailable WebGL canvas yields to its still image and ignores late recovery", () => {
  const getContext = vi.fn(() => null);
  const canvas = Object.assign(new EventTarget(), { getContext, hidden: false });
  const close = drawShader(canvas as unknown as HTMLCanvasElement, "waves");
  expect(canvas.hidden).toBe(true);
  const loss = new Event("webglcontextlost", { cancelable: true });
  canvas.dispatchEvent(loss);
  expect(loss.defaultPrevented).toBe(true);
  canvas.dispatchEvent(new Event("webglcontextrestored"));
  expect(getContext).toHaveBeenCalledTimes(2);
  close();
  canvas.dispatchEvent(new Event("webglcontextrestored"));
  expect(getContext).toHaveBeenCalledTimes(2);
});

test("pausing, recolouring and resuming keep the same scene time", () => {
  const view = display();
  const draw = vi.fn();
  const close = watchBackdrop(view.canvas, vi.fn(), draw);
  view.resize();
  view.tick();
  view.tick();
  expect(draw).toHaveBeenLastCalledWith(50, false);
  view.pause(true);
  view.tick();
  expect(view.frames.size).toBe(0);
  view.tick();
  view.restyle();
  view.tick();
  expect(draw).toHaveBeenLastCalledWith(50, true);
  view.pause(false);
  view.tick();
  expect(draw).toHaveBeenLastCalledWith(50, true);
  view.tick();
  expect(draw).toHaveBeenLastCalledWith(100, false);
  close();
  expect(view.frames.size).toBe(0);
});
