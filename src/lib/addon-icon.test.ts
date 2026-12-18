import { afterEach, expect, test, vi } from "vitest";

const icon = "data:image/webp;base64,YQ==";
const url = "https://example.org/mod.webp";

function image() {
  return {
    src: "",
    getAttribute(name: string) {
      return name === "src" ? this.src || null : null;
    },
    hasAttribute(name: string) {
      return this.getAttribute(name) !== null;
    },
  } as HTMLImageElement;
}

async function setup() {
  vi.resetModules();
  const { addonIcon, restoreAddonIcon } = await import("./addon-icon.ts");
  const match = vi.fn(
    async (): Promise<Response | undefined> =>
      new Response(icon, { headers: { "X-Saved": String(Date.now()) } }),
  );
  const put = vi.fn();
  vi.stubGlobal("caches", { open: async () => ({ match, put }) });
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
    put,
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

test("two rows share a refresh even if the first one disappears during decoding", async () => {
  const { addonIcon, match, put, show, restoreAddonIcon } = await setup();
  match.mockResolvedValueOnce(new Response(icon));
  const decoding = Promise.withResolvers<void>();
  const decode = vi.fn(() => decoding.promise);
  const next = "data:image/webp;base64,Yg==";
  const toDataURL = vi.fn(() => next);
  vi.stubGlobal(
    "Image",
    class {
      naturalWidth = 128;
      naturalHeight = 128;
      decode = decode;
    },
  );
  vi.stubGlobal("document", {
    createElement: () => ({ getContext: () => ({ drawImage: vi.fn() }), toDataURL }),
  });
  vi.stubGlobal("window", { clearTimeout: vi.fn(), setTimeout: vi.fn() });
  const first = image();
  const second = image();
  const stop = addonIcon(url, true)(first);
  addonIcon(url, true)(second);
  show(first);
  show(second);
  await vi.waitFor(() => expect(decode).toHaveBeenCalled());
  expect(second.src).toBe(icon);
  stop?.();
  decoding.resolve();
  await vi.waitFor(() => expect(second.src).toBe(next));
  expect(first.src).toBe(icon);
  expect(decode).toHaveBeenCalledOnce();
  expect(toDataURL).toHaveBeenCalledOnce();
  expect(put).toHaveBeenCalledOnce();
  expect((await restoreAddonIcon(url))?.src).toBe(next);
});

test("a failed refresh keeps the saved thumbnail and permits another attempt", async () => {
  const { addonIcon, match, put, show } = await setup();
  match.mockResolvedValueOnce(new Response(icon));
  const decode = vi.fn().mockRejectedValue(new Error("offline"));
  vi.stubGlobal(
    "Image",
    class {
      decode = decode;
    },
  );
  for (const attempt of [1, 2]) {
    const node = image();
    addonIcon(url, true)(node);
    show(node);
    await vi.waitFor(() => expect(decode).toHaveBeenCalledTimes(attempt));
    expect(node.src).toBe(icon);
  }
  expect(put).not.toHaveBeenCalled();
});

test("the browser can display an uncached icon when its host blocks canvas access", async () => {
  const { addonIcon, match, put, show } = await setup();
  match.mockResolvedValueOnce(undefined);
  const decode = vi.fn().mockRejectedValue(new Error("blocked"));
  vi.stubGlobal(
    "Image",
    class {
      decode = decode;
    },
  );
  const node = image();
  addonIcon(url, false)(node);
  show(node);
  await vi.waitFor(() => expect(match).toHaveBeenCalledOnce());
  expect(decode).not.toHaveBeenCalled();
  expect(node.src).toBe("");
  addonIcon(url, true)(node);
  show(node);
  await vi.waitFor(() => expect(node.src).toBe(url));
  expect(decode).toHaveBeenCalledOnce();
  expect(put).not.toHaveBeenCalled();
});
