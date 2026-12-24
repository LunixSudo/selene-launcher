import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { motionEnabled } from "#lib/state/settings.svelte.ts";
import type { OnNavigate } from "$app/navigation";
import { changePage, revealView } from "./page-motion.ts";

vi.mock("#lib/state/settings.svelte.ts", () => ({ motionEnabled: vi.fn() }));

beforeEach(() => {
  vi.stubGlobal(
    "document",
    Object.assign(new EventTarget(), {
      hidden: false,
      documentElement: { dataset: { style: "solid" } },
    }),
  );
  vi.mocked(motionEnabled).mockReturnValue(true);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

function navigation(from: string, to: string, complete = Promise.resolve()) {
  const target = (path: string) => ({ url: new URL(path, "https://selene.test") });
  return { from: target(from), to: target(to), complete } as OnNavigate;
}

function view() {
  const effects: {
    finish: () => void;
    cancel: () => void;
    options: KeyframeAnimationOptions;
    frames: Keyframe[] | PropertyIndexedKeyframes;
  }[] = [];
  const animate = vi.fn(
    (frames: Keyframe[] | PropertyIndexedKeyframes, options: KeyframeAnimationOptions) => {
      const { promise, resolve, reject } = Promise.withResolvers<void>();
      const cancel = vi.fn(() => reject(new DOMException("Cancelled", "AbortError")));
      effects.push({ finish: resolve, cancel, options, frames });
      return { id: options.id, finished: promise, playState: "running", cancel };
    },
  );
  const host = { animate, querySelector: vi.fn(), inert: false } as unknown as HTMLElement;
  return { host, effects };
}

test("anchors and switching files in the same editor keep the current screen", () => {
  const { host } = view();
  expect(changePage(host, navigation("/friends", "/friends#invitations"))).toBeUndefined();
  expect(
    changePage(
      host,
      navigation("/server-editor?server=a&file=x", "/server-editor?server=a&file=y"),
    ),
  ).toBeUndefined();
  expect(host.animate).not.toHaveBeenCalled();
});

test("hidden windows and reduced motion skip page effects", () => {
  const { host } = view();
  const nav = navigation("/", "/friends");
  vi.mocked(motionEnabled).mockReturnValue(false);
  expect(changePage(host, nav)).toBeUndefined();
  vi.mocked(motionEnabled).mockReturnValue(true);
  Object.assign(document, { hidden: true });
  expect(changePage(host, nav)).toBeUndefined();
  expect(host.animate).not.toHaveBeenCalled();
});

test.each([
  ["/settings", "/friends"],
  ["/servers?server=a", "/servers?server=b"],
])("the last frame of %s is held until %s is ready", async (from, to) => {
  const { host, effects } = view();
  const pending = changePage(host, navigation(from, to));
  expect(host.inert).toBe(true);
  const [exit] = effects;
  if (!exit) throw new Error("Missing exit animation");
  expect(exit.options).toMatchObject({ id: "page-out", fill: "forwards", direction: "reverse" });
  exit.finish();
  const render = await pending;
  expect(host.inert).toBe(true);
  if (!render) throw new Error("Missing navigation callback");
  expect(exit.cancel).not.toHaveBeenCalled();
  expect(effects).toHaveLength(1);
  render();
  expect(host.inert).toBe(false);
  expect(exit.cancel).toHaveBeenCalledOnce();
  expect(effects[1]?.options).toMatchObject({ id: "page-in", fill: "none" });
});

test("glass panels establish their backdrop before their contents are visible", () => {
  document.documentElement.dataset.style = "mica";
  const { host, effects } = view();
  const content = view();
  const panel = view();
  vi.mocked(host.querySelector).mockReturnValue(
    Object.assign(panel.host, {
      matches: () => true,
      children: [content.host],
    }),
  );
  revealView(host);
  expect(effects[0]?.frames).not.toHaveProperty("opacity");
  expect(panel.effects[0]?.frames).toMatchObject([
    { opacity: 0 },
    { opacity: 1, offset: 0.62 },
    { opacity: 1 },
  ]);
  expect(content.effects[0]?.frames).toEqual([
    { opacity: 0, offset: 0 },
    { opacity: 0, offset: 0.35 },
  ]);
});

test("a failed navigation restores input on the current screen", async () => {
  const { host } = view();
  const failed = Promise.withResolvers<void>();
  const pending = changePage(host, navigation("/settings", "/friends", failed.promise));
  expect(host.inert).toBe(true);
  failed.reject(new Error("cancelled"));
  expect(await pending).toBeUndefined();
  expect(host.inert).toBe(false);
});

test("a superseded exit cannot cancel a later reveal", async () => {
  const { host, effects } = view();
  const old = Promise.withResolvers<void>();
  const pending = changePage(host, navigation("/settings", "/friends", old.promise));
  const latest = changePage(host, navigation("/friends", "/skins"));
  expect(latest).toBe(pending);
  old.reject(new Error("superseded"));
  await Promise.resolve();
  expect(host.inert).toBe(true);
  effects[0]?.finish();
  const next = await latest;
  if (!next) throw new Error("Missing navigation callback");
  next();
  expect(await pending).toBe(next);
  expect(effects[0]?.cancel).toHaveBeenCalledOnce();
  expect(effects[1]?.cancel).not.toHaveBeenCalled();
  expect(host.inert).toBe(false);
});

test("returning to the current page during an exit preserves navigation order", async () => {
  const { host, effects } = view();
  const first = changePage(host, navigation("/", "/friends"));
  const back = changePage(host, navigation("/", "/"));
  expect(back).toBe(first);
  effects[0]?.finish();
  const reveal = await back;
  if (!reveal) throw new Error("Missing return callback");
  reveal();
  expect(host.inert).toBe(false);
  expect(effects).toHaveLength(2);
});

test("minimizing during an exit immediately releases navigation", async () => {
  const { host, effects } = view();
  const pending = changePage(host, navigation("/friends", "/"));
  document.dispatchEvent(new Event("visibilitychange"));
  expect(await pending).toBeUndefined();
  expect(effects[0]?.cancel).toHaveBeenCalledOnce();
  expect(host.inert).toBe(false);
});

test("changing layouts cancels an unfinished reveal even when motion was disabled", () => {
  const { host, effects } = view();
  revealView(host);
  vi.mocked(motionEnabled).mockReturnValue(false);
  revealView(host, { distance: 6, duration: 240 });
  expect(effects[0]?.cancel).toHaveBeenCalledOnce();
  expect(host.animate).toHaveBeenCalledOnce();
});
