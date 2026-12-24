import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { overflowTooltip, tooltip } from "./tooltip.ts";

class Label extends EventTarget {
  clientWidth = 72;
  scrollWidth = 72;
  visible = true;
  children: Label[] = [];
  classes = new Set<string>();
  classList = { contains: (name: string) => this.classes.has(name) };
  closest = () => null;
  matches = (selector: string) => selector === ":focus-visible";
  querySelector = () => this.children[0];
  querySelectorAll = () => this.children;
  getClientRects = () => (this.visible ? [{}] : []);
  getBoundingClientRect = () => ({ top: 100, bottom: 140, left: 40, width: 72, height: 40 });

  attach(hint: ReturnType<typeof tooltip>) {
    return hint(this as unknown as HTMLElement);
  }

  hover() {
    this.dispatchEvent(new Event("pointerenter"));
    vi.advanceTimersByTime(500);
  }
}

const append = vi.fn();
const remove = vi.fn();

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("HTMLElement", Label);
  vi.stubGlobal("window", Object.assign(new EventTarget(), { innerWidth: 900, innerHeight: 580 }));
  vi.stubGlobal("document", {
    body: { append },
    createElement: () => Object.assign(new Label(), { setAttribute: vi.fn(), style: {}, remove }),
  });
});

afterEach(() => {
  window.dispatchEvent(new Event("resize"));
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.clearAllMocks();
});

test("a responsive control needs a hint only while its caption is hidden or clipped", () => {
  const button = new Label();
  const caption = new Label();
  button.children.push(caption);
  button.attach(overflowTooltip("Wave", "span"));
  button.hover();
  expect(append).not.toHaveBeenCalled();

  caption.visible = false;
  button.hover();
  expect(append).toHaveBeenCalledWith(expect.objectContaining({ textContent: "Wave" }));
  caption.visible = true;
  window.dispatchEvent(new Event("resize"));
  expect(remove).toHaveBeenCalledOnce();
  button.hover();
  expect(append).toHaveBeenCalledOnce();

  caption.scrollWidth++;
  button.dispatchEvent(new Event("focusin"));
  expect(append).toHaveBeenCalledTimes(2);
});

test("a clipped name counts, an offscreen status label does not", () => {
  const name = new Label();
  const status = new Label();
  status.classes.add("sr-only");
  status.scrollWidth++;
  name.children.push(status);
  name.attach(overflowTooltip("server.properties"));
  name.hover();
  expect(append).not.toHaveBeenCalled();
  name.scrollWidth++;
  name.hover();
  expect(append).toHaveBeenCalledOnce();
});

test("hover and keyboard focus share one hint and Escape closes it", () => {
  const icon = new Label();
  const file = new Label();
  icon.attach(tooltip("Rotate"));
  file.attach(tooltip("config/server.properties"));
  icon.dispatchEvent(new Event("focusin"));
  file.hover();
  expect(append).toHaveBeenCalledTimes(2);
  expect(remove).toHaveBeenCalledOnce();
  window.dispatchEvent(Object.assign(new Event("keydown"), { key: "Escape" }));
  expect(remove).toHaveBeenCalledTimes(2);
});

test("leaving or unmounting cancels the delayed hint", () => {
  const button = new Label();
  const stop = button.attach(tooltip("Rotate"));
  button.dispatchEvent(new Event("pointerenter"));
  button.dispatchEvent(new Event("pointerleave"));
  vi.advanceTimersByTime(500);
  button.dispatchEvent(new Event("pointerenter"));
  stop?.();
  button.hover();
  expect(append).not.toHaveBeenCalled();
});
