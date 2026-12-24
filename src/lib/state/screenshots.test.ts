import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type Screenshot } from "#lib/api.ts";
import { ScreenshotGalleryState } from "./screenshots.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));
vi.mock("#lib/api.ts", () => ({
  api: { screenshots: vi.fn(), openScreenshot: vi.fn(), deleteScreenshot: vi.fn() },
}));

const shot: Screenshot = { name: "home.png", path: "one/home.png", takenAt: null, size: 4 };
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
    gallery.askDelete(shot);
    await gallery.remove();
    await gallery.run("open", shot);
  }
  expect(api.openScreenshot).not.toHaveBeenCalled();
  expect(api.deleteScreenshot).not.toHaveBeenCalled();
  next.askDelete(other);
  next.confirming = false;
  await next.remove();
  expect(api.deleteScreenshot).not.toHaveBeenCalled();
  next.askDelete(other);
  await next.remove();
  expect(api.deleteScreenshot).toHaveBeenCalledWith("two", other);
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
  expect(api.openScreenshot).toHaveBeenCalledWith("one", shot);
  const removal = Promise.withResolvers<void>();
  vi.mocked(api.deleteScreenshot).mockReturnValueOnce(removal.promise);
  gallery.askDelete(shot);
  const pending = gallery.remove();
  await gallery.remove();
  expect(api.deleteScreenshot).toHaveBeenCalledTimes(1);
  removal.reject("locked");
  await expect(pending).rejects.toBe("locked");
  expect(gallery.confirming).toBe(true);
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

test("the viewer stays in the selected list and forgets its selection on a reload", async () => {
  const end = { ...shot, name: "end.png", path: "one/end.png" };
  vi.mocked(api.screenshots).mockResolvedValue([shot, end]);
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.show(other);
  expect(gallery.selected).toBeNull();
  gallery.show(shot);
  expect(gallery.selected).toBe(shot);
  gallery.select(-1);
  expect(gallery.selected).toBe(shot);
  gallery.select(1);
  expect(gallery.selected).toBe(end);
  gallery.select(2);
  expect(gallery.selected).toBe(end);
  await gallery.load();
  expect(gallery.selected).toBeNull();
});

test("a stale deletion confirmation does nothing after refresh", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.askDelete(shot);
  vi.mocked(api.screenshots).mockResolvedValue([{ ...shot, size: 128 }]);
  await gallery.load();
  await gallery.remove();
  expect(api.deleteScreenshot).not.toHaveBeenCalled();
  expect(gallery.confirming).toBe(false);
  expect(gallery.shots?.[0]?.size).toBe(128);
});

test("starting the game keeps the viewer open and exiting updates the list in place", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.show(shot);
  const original = gallery.shots;
  await gallery.setRunning(false);
  await gallery.setRunning(true);
  await gallery.setRunning(true);
  expect(api.screenshots).toHaveBeenCalledOnce();
  const read = Promise.withResolvers<Screenshot[]>();
  vi.mocked(api.screenshots).mockReturnValueOnce(read.promise);
  const pending = gallery.setRunning(false);
  expect(gallery.shots).toBe(original);
  expect(gallery.selected).toBe(shot);
  read.resolve([{ ...shot }]);
  await pending;
  expect(gallery.shots).toBe(original);
  const fresh = { ...shot, path: "one/new.png", name: "new.png" };
  vi.mocked(api.screenshots).mockResolvedValueOnce([fresh, { ...shot }]);
  await gallery.setRunning(true);
  await gallery.setRunning(false);
  expect(gallery.selected).toBe(shot);
  expect(gallery.index).toBe(1);
  expect(gallery.shots?.[0]).toBe(fresh);
});

test("replaced images lose their selection, failure and delete confirmation on game exit", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.show(shot);
  gallery.unreadable.add(shot);
  const updated = { ...shot, takenAt: "2026-10-12T10:00:00Z" };
  vi.mocked(api.screenshots).mockResolvedValueOnce([updated]);
  await gallery.setRunning(true);
  await gallery.setRunning(false);
  expect(gallery.index).toBe(-1);
  expect(gallery.unreadable.size).toBe(0);
  gallery.askDelete(updated);
  vi.mocked(api.screenshots).mockResolvedValueOnce([{ ...updated, size: 12 }]);
  await gallery.setRunning(true);
  await gallery.setRunning(false);
  await gallery.remove();
  expect(gallery.confirming).toBe(false);
  expect(api.deleteScreenshot).not.toHaveBeenCalled();
});

test("a failed background read keeps the current shot until a successful retry", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.show(shot);
  vi.mocked(api.screenshots).mockRejectedValueOnce("busy");
  await gallery.setRunning(true);
  await gallery.setRunning(false);
  expect(gallery.loadError).toBe("busy");
  expect(gallery.selected).toBe(shot);
  await gallery.setRunning(true);
  await gallery.setRunning(false);
  expect(gallery.loadError).toBe("");
  expect(gallery.selected).toBe(shot);
});

test("a read that races with removal cannot restore a deleted screenshot", async () => {
  const gallery = new ScreenshotGalleryState("one");
  await gallery.load();
  gallery.askDelete(shot);
  await gallery.setRunning(true);
  const read = Promise.withResolvers<Screenshot[]>();
  vi.mocked(api.screenshots).mockReturnValueOnce(read.promise).mockResolvedValueOnce([]);
  const pending = gallery.setRunning(false);
  await gallery.remove();
  read.resolve([shot]);
  await pending;
  expect(api.screenshots).toHaveBeenCalledTimes(3);
  expect(gallery.shots).toEqual([]);
  expect(gallery.confirming).toBe(false);
});

test("exiting during an action coalesces reads and ignores replies after disconnect", async () => {
  const gallery = new ScreenshotGalleryState("one");
  const disconnect = gallery.connect();
  await Promise.resolve();
  const action = Promise.withResolvers<void>();
  vi.mocked(api.openScreenshot).mockReturnValueOnce(action.promise);
  const open = gallery.run("open", shot);
  for (let i = 0; i < 2; i++) {
    await gallery.setRunning(true);
    await gallery.setRunning(false);
  }
  expect(api.screenshots).toHaveBeenCalledOnce();
  const read = Promise.withResolvers<Screenshot[]>();
  vi.mocked(api.screenshots).mockReturnValueOnce(read.promise);
  action.resolve();
  await open;
  expect(api.screenshots).toHaveBeenCalledTimes(2);
  disconnect();
  read.resolve([]);
  await read.promise;
  expect(gallery.shots).toEqual([shot]);
});
