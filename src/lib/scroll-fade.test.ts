import { afterEach, expect, test, vi } from "vitest";
import { scrollFade } from "./scroll-fade.ts";
import { settings } from "./state/settings.svelte.ts";

vi.mock("./state/settings.svelte.ts", () => ({ settings: { scrollFade: true } }));

afterEach(() => {
  settings.scrollFade = true;
  vi.unstubAllGlobals();
});

function pane() {
  let resize!: () => void;
  const observe = vi.fn();
  const disconnect = vi.fn();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe = observe;
      disconnect = disconnect;
      constructor(update: () => void) {
        resize = update;
      }
    },
  );
  vi.stubGlobal(
    "MutationObserver",
    class {
      observe = observe;
      disconnect = disconnect;
    },
  );
  vi.stubGlobal("cancelAnimationFrame", vi.fn());

  const measure = vi.fn(() => 300);
  let top = 0;
  let height = 600;
  const node = Object.assign(new EventTarget(), {
    children: [],
    classList: { toggle: vi.fn(), remove: vi.fn() },
    style: { setProperty: vi.fn(), removeProperty: vi.fn() },
  });
  Object.defineProperties(node, {
    scrollHeight: { get: () => height },
    clientHeight: { get: measure },
    scrollTop: {
      get: () => top,
      set: (value: number) => {
        top = Math.min(value, height - 300);
      },
    },
  });
  return {
    node: node as unknown as HTMLElement,
    measure,
    observe,
    disconnect,
    layout: (size = height) => {
      height = size;
      resize();
    },
  };
}

test("the first mask uses the browser's layout without measuring unfinished content", () => {
  const { node, measure, layout } = pane();
  const stop = scrollFade(node);
  expect(measure).not.toHaveBeenCalled();
  layout();
  expect(node.classList.toggle).toHaveBeenCalledWith("scroll-fade", true);
  expect(node.style.setProperty).toHaveBeenCalledWith("--fade-bottom", "28px");
  layout(300);
  expect(node.classList.toggle).toHaveBeenLastCalledWith("scroll-fade", false);
  stop?.();
});

test("a disabled fade only watches content while waiting for the saved position", () => {
  settings.scrollFade = false;
  const { node, disconnect, layout } = pane();
  const position = { top: 740 };
  const stop = scrollFade(node, position);
  layout();
  expect(node.scrollTop).toBe(300);
  node.dispatchEvent(new Event("scroll"));
  expect(position.top).toBe(740);
  expect(disconnect).not.toHaveBeenCalled();
  layout(1300);
  expect(node.scrollTop).toBe(740);
  expect(disconnect).toHaveBeenCalledTimes(2);
  node.scrollTop = 470;
  node.dispatchEvent(new Event("scroll"));
  expect(position.top).toBe(470);
  stop?.();
  node.scrollTop = 90;
  node.dispatchEvent(new Event("scroll"));
  expect(position.top).toBe(470);
});

test("manual scrolling wins over a late list, even with no fade", () => {
  settings.scrollFade = false;
  const { node, layout } = pane();
  const position = { top: 740 };
  const stop = scrollFade(node, position);
  layout();
  node.scrollTop = 130;
  node.dispatchEvent(new Event("scroll"));
  layout(1300);
  expect(position.top).toBe(130);
  expect(node.scrollTop).toBe(130);
  stop?.();
});

test("a new list with no fade or pending position needs no observers", () => {
  settings.scrollFade = false;
  const { node, observe } = pane();
  const stop = scrollFade(node, { top: 0 });
  expect(observe).not.toHaveBeenCalled();
  stop?.();
});
