import { afterEach, expect, test, vi } from "vitest";
import { fadePlaceholder, fitCatalog, fold, trackPlaceholder } from "./list-motion.ts";

vi.mock("#lib/state/settings.svelte.ts", () => ({ motionEnabled: () => true }));

afterEach(() => {
  vi.unstubAllGlobals();
});

test("folding a long group gives the visible rows time to move", () => {
  vi.stubGlobal("CSS", { supports: () => false });
  vi.stubGlobal("window", { innerHeight: 600 });
  vi.stubGlobal("getComputedStyle", () => ({ marginTop: "8px" }));
  const node = { getBoundingClientRect: () => ({ height: 30000 }) } as unknown as HTMLElement;
  const { css } = fold(node);
  const start = css?.(0, 1);
  expect(start).toContain("height: 0px");
  expect(start).toContain("margin-top: 0px");
  expect(css?.(0.5, 0.5)).toContain("height: 300px");
  expect(css?.(1, 0)).toContain("height: 30000px");
  expect(css?.(1, 0)).toContain("margin-top: 8px");
});

test("a group keeps its intrinsic height when the layout changes during a fold", () => {
  vi.stubGlobal("CSS", { supports: () => true });
  vi.stubGlobal("window", { innerHeight: 600 });
  vi.stubGlobal("getComputedStyle", () => ({ marginTop: "9px" }));
  const node = { getBoundingClientRect: () => ({ height: 900 }) } as unknown as HTMLElement;
  const { css } = fold(node, { edge: 48 });
  expect(css?.(0.5, 0.5)).toContain("calc-size(auto,");
  expect(css?.(0.5, 0.5)).toContain("mask-image: linear-gradient");
  const end = css?.(1, 0);
  expect(end).toContain("size * 1)");
  expect(end).toContain("mask-image: none");
  expect(end).not.toContain("900px");
});

test("quick reads skip the outro while the placeholder is still invisible", () => {
  const skeleton = { closest: () => null } as unknown as HTMLElement;
  const style = { opacity: "0" };
  vi.stubGlobal("getComputedStyle", () => style);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      disconnect() {}
    },
  );
  vi.stubGlobal("requestAnimationFrame", (paint: FrameRequestCallback) => paint(0));
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
  const dispose = trackPlaceholder(skeleton);
  expect(fadePlaceholder(skeleton).duration).toBe(0);
  style.opacity = "0.35";
  const visible = fadePlaceholder(skeleton);
  expect(visible.duration).toBe(39);
  expect(visible.css?.(1, 0)).toBe("opacity: 0.35");
  style.opacity = "1";
  expect(fadePlaceholder(skeleton).duration).toBe(110);
  dispose();
});

function observeSize() {
  const observe = vi.fn();
  const disconnect = vi.fn();
  let resize!: (entries: { contentRect: { y: number; height: number } }[]) => void;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe = observe;
      disconnect = disconnect;

      constructor(callback: typeof resize) {
        resize = callback;
      }
    },
  );
  return {
    observe,
    disconnect,
    resize: (height: number, y = 0) => resize([{ contentRect: { y, height } }]),
  };
}

test("the catalog resizes its backdrop from the visible edge and leaves pagination alone", () => {
  const { resize, disconnect } = observeSize();
  vi.stubGlobal("document", { hidden: false });
  vi.stubGlobal("getComputedStyle", () => ({ paddingBottom: "8px", height: "170px" }));
  const viewport = {
    clientHeight: 420,
    scrollTop: 24,
    getBoundingClientRect: () => ({ top: 100 }),
  };
  const cancel = vi.fn();
  const animate = vi.fn(() => ({ cancel, playState: "running" }));
  const dispose = fitCatalog({
    closest: () => viewport,
    getBoundingClientRect: () => ({ top: 168 }),
    animate,
  } as unknown as HTMLElement);
  resize(1000);
  resize(2000);
  expect(animate).not.toHaveBeenCalled();
  resize(83);
  expect(animate).toHaveBeenCalledWith(
    { height: ["320px", "83px"] },
    expect.objectContaining({ pseudoElement: "::before" }),
  );
  resize(3000);
  expect(cancel).toHaveBeenCalledOnce();
  expect(animate).toHaveBeenLastCalledWith({ height: ["170px", "320px"] }, expect.anything());
  dispose?.();
  expect(disconnect).toHaveBeenCalledOnce();
  expect(cancel).toHaveBeenCalledTimes(2);
});

test("a fading placeholder stays inside the scrollable panel when the window resizes", () => {
  const panel = { getBoundingClientRect: () => ({ top: 192.25 }) };
  let top = 192.25;
  const skeleton = {
    closest: () => panel,
    getBoundingClientRect: () => ({ top }),
    style: { maxHeight: "" },
  } as unknown as HTMLElement;
  const { observe, disconnect, resize } = observeSize();
  vi.stubGlobal("requestAnimationFrame", () => 1);
  vi.stubGlobal("cancelAnimationFrame", vi.fn());

  const dispose = trackPlaceholder(skeleton);
  expect(observe).toHaveBeenCalledWith(panel);
  expect(skeleton.style.maxHeight).toBe("0px");
  resize(357.5);
  expect(skeleton.style.maxHeight).toBe("357px");

  top += 72.5;
  resize(438, 8);
  expect(skeleton.style.maxHeight).toBe("373px");
  resize(60);
  expect(skeleton.style.maxHeight).toBe("0px");
  dispose();
  expect(disconnect).toHaveBeenCalledOnce();
  expect(cancelAnimationFrame).toHaveBeenCalledWith(1);
});
