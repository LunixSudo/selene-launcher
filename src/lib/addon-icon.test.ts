import { afterEach, expect, test, vi } from "vitest";

const icon = "data:image/webp;base64,YQ==";
const url = "https://example.org/mod.webp";

function image() {
  return {
    src: "",
    getAttribute(name: string) {
      return name === "src" ? this.src || null : null;
    },
  } as HTMLImageElement;
}

async function setup() {
  vi.resetModules();
  const { addonIcon, restoreAddonIcon } = await import("./addon-icon.ts");
  const match = vi.fn(
    async () => new Response(icon, { headers: { "X-Saved": String(Date.now()) } }),
  );
  vi.stubGlobal("caches", { open: async () => ({ match }) });
  let visible: (entries: { isIntersecting: boolean; target: Element }[]) => void;
  const observe = vi.fn();
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      observe = observe;
      unobserve = vi.fn();

      constructor(callback: typeof visible) {
        visible = callback;
      }
    },
  );
  return {
    addonIcon,
    restoreAddonIcon,
    match,
    observe,
    show: (target: Element) => visible([{ isIntersecting: true, target }]),
  };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

test("the folder preview shares a local read with a row opened before it finishes", async () => {
  const { addonIcon, match, show, restoreAddonIcon } = await setup();
  const pending = restoreAddonIcon(url);
  const first = image();
  addonIcon(url, false)(first);
  show(first);
  await pending;
  await vi.waitFor(() => expect(first.src).toBe(icon));
  expect(match).toHaveBeenCalledOnce();
});

test("returning to a folder restores the last thumbnail before intersection or disk access", async () => {
  const { addonIcon, match, show, observe } = await setup();
  const first = image();
  const stop = addonIcon(url, false)(first);
  show(first);
  await vi.waitFor(() => expect(first.src).toBe(icon));
  stop?.();

  const next = image();
  addonIcon(url, false)(next);
  expect(next.src).toBe(icon);
  addonIcon(url, true)(next);
  expect(match).toHaveBeenCalledOnce();
  expect(observe).toHaveBeenCalledOnce();
});

test("a delayed thumbnail read cannot replace the icon of a different file", async () => {
  const { addonIcon, match, show } = await setup();
  const read = Promise.withResolvers<Response>();
  match.mockReturnValueOnce(read.promise);
  const node = image();
  const stop = addonIcon(url, false)(node);
  show(node);
  await vi.waitFor(() => expect(match).toHaveBeenCalledOnce());
  stop?.();
  const replacement = "data:image/png;base64,Yg==";
  node.src = replacement;
  read.resolve(new Response(icon));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(node.src).toBe(replacement);
});
