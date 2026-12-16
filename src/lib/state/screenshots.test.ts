import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type Screenshot } from "#lib/api.ts";
import { ScreenshotGalleryState } from "./screenshots.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));
vi.mock("#lib/api.ts", () => ({
  api: { screenshots: vi.fn(), openScreenshot: vi.fn(), deleteScreenshot: vi.fn() },
}));

const shot: Screenshot = { name: "home.png", path: "one/home.png", takenAt: null };
const other = { ...shot, path: "two/home.png" };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.screenshots).mockResolvedValue([shot]);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

test("actions require the current instance's screenshot even when names match", async () => {
  const first = new ScreenshotGalleryState("one");
  const disconnect = first.connect();
  await Promise.resolve();
  expect(first.shots).toEqual([shot]);
  disconnect();
  const next = new ScreenshotGalleryState("two");
  vi.mocked(api.screenshots).mockResolvedValue([other]);
  await next.load();
  for (const gallery of [first, next]) {
    await gallery.run("delete", shot);
    await gallery.run("open", shot);
  }
  expect(api.openScreenshot).not.toHaveBeenCalled();
  expect(api.deleteScreenshot).not.toHaveBeenCalled();
  await next.run("delete", other);
  expect(api.deleteScreenshot).toHaveBeenCalledWith("two", "home.png");
  expect(next.shots).toEqual([]);
});

test("an older result cannot replace a failed list or its retry", async () => {
  const old = Promise.withResolvers<Screenshot[]>();
  vi.mocked(api.screenshots).mockReturnValueOnce(old.promise).mockRejectedValueOnce("offline");
  const gallery = new ScreenshotGalleryState("one");
  const pending = gallery.load();
  await gallery.load();
  expect(gallery.loadError).toBe("offline");
  expect(gallery.shots).toBeNull();
  await gallery.load();
  old.resolve([]);
  await pending;
  expect(gallery.loadError).toBe("");
  expect(gallery.shots).toEqual([shot]);
});

test("a failed action preserves the image, and a pending removal runs only once", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  vi.mocked(api.openScreenshot).mockRejectedValueOnce("unavailable");
  await gallery.run("open", shot);
  expect(gallery.error).toBe("unavailable");
  const removal = Promise.withResolvers<void>();
  vi.mocked(api.deleteScreenshot).mockReturnValueOnce(removal.promise);
  const pending = gallery.run("delete", shot);
  await gallery.run("delete", shot);
  expect(api.deleteScreenshot).toHaveBeenCalledTimes(1);
  removal.reject("locked");
  await pending;
  expect(gallery.error).toBe("locked");
  expect(gallery.shots).toEqual([shot]);
  expect(gallery.working).toBe(false);
});

test("copy ignores a late image after navigation and rejects invalid responses", async () => {
  const image = Promise.withResolvers<Response>();
  const write = vi.fn();
  vi.stubGlobal("navigator", { clipboard: { write } });
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(new Response("", { status: 404 }))
      .mockResolvedValueOnce(new Response("text"))
      .mockReturnValueOnce(image.promise),
  );
  const gallery = new ScreenshotGalleryState("one");
  const disconnect = gallery.connect();
  await Promise.resolve();
  await gallery.run("copy", shot);
  expect(gallery.error).toContain("Cannot read");
  await gallery.run("copy", shot);
  expect(gallery.error).toContain("Expected a PNG");
  const copy = gallery.run("copy", shot);
  disconnect();
  image.resolve(new Response(new Blob(["data"], { type: "image/png" })));
  await copy;
  expect(write).not.toHaveBeenCalled();
  expect(gallery.error).toBe("");
});

test("the copied indicator expires and disconnect clears its timer", async () => {
  vi.useFakeTimers();
  const write = vi.fn();
  vi.stubGlobal("navigator", { clipboard: { write } });
  vi.stubGlobal("ClipboardItem", class {});
  vi.stubGlobal("fetch", async () => new Response(new Blob(["data"], { type: "image/png" })));
  const gallery = new ScreenshotGalleryState("one");
  const disconnect = gallery.connect();
  await Promise.resolve();
  await gallery.run("copy", shot);
  expect(write).toHaveBeenCalledOnce();
  expect(gallery.copied).toBe(shot.name);
  vi.advanceTimersByTime(1500);
  expect(gallery.copied).toBe("");
  await gallery.run("copy", shot);
  disconnect();
  expect(vi.getTimerCount()).toBe(0);
});
