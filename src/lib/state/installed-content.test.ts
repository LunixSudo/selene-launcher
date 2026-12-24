import { afterEach, assert, beforeEach, expect, test, vi } from "vitest";
import { api, type ContentUpdate, type InstalledFile } from "#lib/api.ts";
import { ContentPreviews, InstalledContent } from "./installed-content.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: {
    installedContent: vi.fn(),
    refreshInstalledLabels: vi.fn(),
    checkUpdates: vi.fn(),
    updateContent: vi.fn(),
    installContent: vi.fn(),
    setContentEnabled: vi.fn(),
    removeContent: vi.fn(),
  },
}));

const file: InstalledFile = {
  fileName: "pack.zip",
  enabled: true,
  sha1: "abc",
  size: 12,
  title: null,
  iconUrl: null,
  versionNumber: null,
  project: null,
  issues: [],
  fitsVersion: null,
};
const update: ContentUpdate = { fileName: file.fileName, title: "Test", from: "1", to: "2" };

afterEach(() => {
  vi.unstubAllGlobals();
});

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.installedContent).mockResolvedValue([file]);
  vi.mocked(api.checkUpdates).mockResolvedValue([update]);
});

test("local titles appear before the catalog and stay read-only during lookup", async () => {
  const list = new InstalledContent("a", "mod", null);
  const result = Promise.withResolvers<InstalledFile[]>();
  const local = { ...file, title: "Just Enough Items" };
  vi.mocked(api.installedContent).mockReturnValueOnce(result.promise);
  const read = list.load();
  const preview = vi.mocked(api.installedContent).mock.calls[0]?.[3];
  assert.isDefined(preview);
  preview([local]);
  expect(list.files).toEqual([local]);
  expect(list.canEdit).toBe(false);
  await list.setEnabled(local, false);
  await list.remove(local);
  await list.checkUpdates();
  expect(api.setContentEnabled).not.toHaveBeenCalled();
  expect(api.removeContent).not.toHaveBeenCalled();
  expect(api.checkUpdates).not.toHaveBeenCalled();
  const verified = { ...local, fitsVersion: false, versionNumber: "4.24" };
  result.resolve([verified]);
  await read;
  expect(list.canEdit).toBe(true);
  preview([local]);
  expect(list.files).toEqual([verified]);
});

test("immediate previews are visible while a summary joins the current scan", async () => {
  const list = new InstalledContent("a", "mod", null);
  const result = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockImplementationOnce((_id, _kind, _world, preview) => {
    preview([file]);
    return result.promise;
  });
  const read = list.load();
  const summary = list.initialHashes();
  expect(list.files).toEqual([file]);
  expect(list.canEdit).toBe(false);
  result.resolve([{ ...file, sha1: "verified" }]);
  await read;
  expect(await summary).toEqual(["verified"]);
  expect(await list.initialHashes()).toBeNull();
  expect(api.installedContent).toHaveBeenCalledTimes(1);
});

test("late previews cannot replace a newer read or unlock a failed list", async () => {
  const list = new InstalledContent("a", "resourcePack", null);
  const one = Promise.withResolvers<InstalledFile[]>();
  const two = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(one.promise).mockReturnValueOnce(two.promise);
  const old = list.load();
  const next = list.load();
  const [first, second] = vi.mocked(api.installedContent).mock.calls;
  assert.isDefined(first);
  assert.isDefined(second);
  second[3]([file]);
  first[3]([]);
  expect(list.files).toEqual([file]);
  two.reject("cannot read");
  await next;
  one.resolve([]);
  await old;
  expect(list.canEdit).toBe(false);
  expect(list.error).toBe("cannot read");
  await list.load();
  expect(list.canEdit).toBe(true);
  expect(list.error).toBeNull();
});

test("returning to the same selection never reuses pending reads from the previous visit", async () => {
  const delayed = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(delayed.promise);
  const old = new InstalledContent("a", "dataPack", "one");
  const pending = old.load();
  const next = new InstalledContent("b", "dataPack", "two");
  expect(next.files).toBeNull();
  await next.load();
  const reopened = new InstalledContent("a", "dataPack", "one");
  await reopened.load();
  delayed.reject("offline");
  await pending;
  expect(old.error).toBe("offline");
  for (const list of [next, reopened]) {
    expect(list.files).toEqual([file]);
    expect(list.error).toBeNull();
  }
});

test("only the latest read of a folder can change its files or error", async () => {
  const slow = Promise.withResolvers<InstalledFile[]>();
  const failed = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent)
    .mockReturnValueOnce(slow.promise)
    .mockReturnValueOnce(failed.promise);
  const list = new InstalledContent("a", "mod", null);
  const earlier = [list.load(), list.load()];
  await list.load();
  failed.reject("offline");
  slow.resolve([]);
  await Promise.all(earlier);
  expect(list.files).toEqual([file]);
  expect(list.error).toBeNull();
});

test("a folder refresh invalidates a check without clearing a newer check", async () => {
  const old = Promise.withResolvers<ContentUpdate[]>();
  const current = Promise.withResolvers<ContentUpdate[]>();
  vi.mocked(api.checkUpdates).mockReturnValueOnce(old.promise).mockReturnValueOnce(current.promise);
  const list = new InstalledContent("a", "dataPack", "world");
  await list.load();
  const first = list.checkUpdates();
  await list.load();
  const second = list.checkUpdates();
  await list.checkUpdates();
  old.reject("offline");
  await first;
  expect(list.checking).toBe(true);
  expect(list.error).toBeNull();
  expect(list.updates).toBeNull();
  current.resolve([update]);
  await second;
  expect(list.updates).toEqual([update]);
  expect(api.checkUpdates).toHaveBeenCalledTimes(2);
  expect(api.checkUpdates).toHaveBeenCalledWith("a", "dataPack", "world");
});

test("a check cannot start on old file names while a new list is loading", async () => {
  const list = new InstalledContent("a", "mod", null);
  await list.load();
  const delayed = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(delayed.promise);
  const scan = list.load();
  await list.checkUpdates();
  delayed.resolve([]);
  await scan;
  expect(api.checkUpdates).not.toHaveBeenCalled();
  expect(list.updates).toBeNull();
  expect(list.files).toEqual([]);
});

test("a failed update can be retried and a double click installs only once", async () => {
  const list = new InstalledContent("a", "resourcePack", null);
  await list.load();
  await list.checkUpdates();
  expect(list.updateVersion(file.fileName)).toBe("2");
  expect(list.updateVersion("other.zip")).toBeUndefined();
  vi.mocked(api.updateContent).mockRejectedValueOnce("offline").mockResolvedValueOnce(1);
  expect(await list.updateAll()).toBe(0);
  expect(list.error).toBe("offline");
  expect(list.updates).toEqual([update]);
  expect(list.updateVersion(file.fileName)).toBe("2");
  expect(await Promise.all([list.updateAll(), list.updateAll()])).toEqual([1, 0]);
  expect(api.updateContent).toHaveBeenCalledTimes(2);
  expect(list.error).toBeNull();
  expect(list.updates).toEqual([]);
  expect(list.updateVersion(file.fileName)).toBeUndefined();
});

test("a toggle blocks a second write and defers watcher events until the change completes", async () => {
  const change = Promise.withResolvers<void>();
  vi.mocked(api.setContentEnabled).mockReturnValueOnce(change.promise);
  const list = new InstalledContent("a", "resourcePack", null);
  await list.load();
  const first = list.setEnabled(file, false);
  expect(list.canEdit).toBe(false);
  list.folderChanged();
  list.folderChanged();
  await list.setEnabled(file, false);
  await list.remove(file);
  await list.installMissing([{ source: "modrinth", id: "other" }]);
  expect(api.setContentEnabled).toHaveBeenCalledOnce();
  expect(api.removeContent).not.toHaveBeenCalled();
  expect(api.installContent).not.toHaveBeenCalled();
  expect(api.installedContent).toHaveBeenCalledOnce();
  change.resolve();
  await first;
  expect(api.installedContent).toHaveBeenCalledTimes(2);
  expect(list.canEdit).toBe(true);
});

test("a failed switch is retryable without changing the displayed state", async () => {
  const list = new InstalledContent("a", "resourcePack", null);
  await list.load();
  vi.mocked(api.setContentEnabled).mockRejectedValueOnce("busy");
  await expect(list.setEnabled(file, false)).rejects.toBe("busy");
  expect(list.files).toEqual([file]);
  expect(list.canEdit).toBe(true);
  await list.setEnabled(file, false);
  expect(api.setContentEnabled).toHaveBeenCalledTimes(2);
});

test("the list cannot be edited until an update finishes", async () => {
  const list = new InstalledContent("a", "resourcePack", null);
  await list.load();
  await list.checkUpdates();
  const update = Promise.withResolvers<number>();
  vi.mocked(api.updateContent).mockReturnValueOnce(update.promise);
  const pending = list.updateAll();
  await list.setEnabled(file, false);
  await list.remove(file);
  expect(api.setContentEnabled).not.toHaveBeenCalled();
  expect(api.removeContent).not.toHaveBeenCalled();
  update.resolve(1);
  expect(await pending).toBe(1);
  expect(list.canEdit).toBe(true);
});

test("removal is tied to the exact file shown to the player", async () => {
  const list = new InstalledContent("a", "resourcePack", null);
  await list.load();
  const change = Promise.withResolvers<void>();
  vi.mocked(api.removeContent).mockReturnValueOnce(change.promise);
  const first = list.remove(file);
  await list.remove(file);
  expect(api.removeContent).toHaveBeenCalledOnce();
  expect(api.removeContent).toHaveBeenCalledWith("a", "resourcePack", null, {
    fileName: file.fileName,
    sha1: file.sha1,
  });
  change.resolve();
  await first;
});

test("a failed removal leaves the original data and can be retried", async () => {
  const list = new InstalledContent("a", "dataPack", "world");
  await list.load();
  vi.mocked(api.removeContent).mockRejectedValueOnce("locked");
  await expect(list.remove(file)).rejects.toBe("locked");
  expect(list.canEdit).toBe(true);
  expect(list.files).toEqual([file]);
  vi.mocked(api.installedContent).mockResolvedValueOnce([]);
  await list.remove(file);
  expect(api.removeContent).toHaveBeenCalledWith("a", "dataPack", "world", {
    fileName: "pack.zip",
    sha1: file.sha1,
  });
  expect(list.files).toEqual([]);
  expect(list.error).toBeNull();
});

test("changes during a scan cause one follow-up read, even when the scan fails", async () => {
  const slow = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(slow.promise);
  const list = new InstalledContent("a", "mod", null);
  const scan = list.load();
  for (let i = 0; i < 5; i++) list.folderChanged();
  expect(api.installedContent).toHaveBeenCalledTimes(1);
  slow.reject("locked");
  await scan;
  expect(api.installedContent).toHaveBeenCalledTimes(2);
  expect(list.files).toEqual([file]);
  expect(list.error).toBeNull();
});

test("a download defers folder changes and explicit refreshes until it ends", async () => {
  const list = new InstalledContent("a", "dataPack", "one");
  list.sync(false, 0);
  await list.load();
  list.sync(true, 0);
  list.folderChanged();
  list.sync(true, 1);
  list.folderChanged();
  expect(api.installedContent).toHaveBeenCalledTimes(1);
  list.sync(false, 1);
  list.sync(false, 1);
  expect(api.installedContent).toHaveBeenCalledTimes(2);
  expect(api.installedContent).toHaveBeenLastCalledWith(
    "a",
    "dataPack",
    "one",
    expect.any(Function),
  );
});

function frames() {
  const calls: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (fn: FrameRequestCallback) => calls.push(fn));
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
  return () => calls.shift()?.(0);
}

const identified: InstalledFile = {
  ...file,
  title: "Previous",
  project: { id: "one", source: "modrinth" },
  fitsVersion: false,
  iconUrl: "https://example.org/old.png",
};

test("returning to a folder shows its labels immediately but waits for fresh file permissions", async () => {
  frames();
  const previews = new ContentPreviews("a");
  const first = new InstalledContent("a", "mod", null, previews);
  vi.mocked(api.installedContent).mockResolvedValueOnce([identified]);
  await first.load();
  const next = new InstalledContent("a", "mod", null, previews);
  expect(next.visibleFiles).toEqual([{ ...identified, project: null, fitsVersion: null }]);
  expect(next.files).toBeNull();
  expect(next.canEdit).toBe(false);
  await next.remove(identified);
  await next.checkUpdates();
  expect(api.removeContent).not.toHaveBeenCalled();
  expect(api.checkUpdates).not.toHaveBeenCalled();
  vi.mocked(api.installedContent).mockResolvedValueOnce([]);
  await next.load();
  expect(next.visibleFiles).toEqual([]);
  expect(next.canEdit).toBe(true);
  expect(new InstalledContent("a", "mod", null, previews).visibleFiles).toEqual([]);
});

test("failed reads clear previews and a late summary cannot bring old files back", async () => {
  const previews = new ContentPreviews("a");
  const late = previews.background("mod");
  const list = new InstalledContent("a", "mod", null, previews);
  await list.load();
  late([identified]);
  const next = new InstalledContent("a", "mod", null, previews);
  expect(next.visibleFiles).toEqual([file]);
  vi.mocked(api.installedContent).mockRejectedValueOnce("unreadable");
  await next.load();
  expect(next.visibleFiles).toBeNull();
  expect(next.readFailed).toBe(true);
  expect(new InstalledContent("a", "mod", null, previews).visibleFiles).toBeNull();
});

test("previews are limited to the opening rows of one instance and never shared by worlds", async () => {
  const previews = new ContentPreviews("a");
  previews.background("mod")(Array.from({ length: 500 }, () => file));
  expect(new InstalledContent("a", "mod", null, previews).visibleFiles).toHaveLength(24);
  expect(new InstalledContent("b", "mod", null, previews).visibleFiles).toBeNull();
  expect(new InstalledContent("a", "shaderPack", null, previews).visibleFiles).toBeNull();
  await new InstalledContent("a", "dataPack", "one", previews).load();
  expect(new InstalledContent("a", "dataPack", "two", previews).visibleFiles).toBeNull();
  previews.clear();
  expect(new InstalledContent("a", "mod", null, previews).visibleFiles).toBeNull();
});

test("fresh titles and icons wait for the checked rows to paint and never change their status", async () => {
  const frame = frames();
  const list = new InstalledContent("a", "mod", null);
  const updated = { title: "New", iconUrl: "https://example.org/new.png" };
  vi.mocked(api.installedContent).mockResolvedValueOnce([identified]);
  vi.mocked(api.refreshInstalledLabels).mockResolvedValueOnce({ abc: updated });
  await list.load();
  expect(list.canEdit).toBe(true);
  expect(list.allowIconRequests).toBe(false);
  frame();
  expect(api.refreshInstalledLabels).not.toHaveBeenCalled();
  expect(list.files).toEqual([identified]);
  frame();
  expect(api.refreshInstalledLabels).toHaveBeenCalledWith(["abc"]);
  await Promise.resolve();
  expect(list.files).toEqual([{ ...identified, ...updated }]);
  expect(list.allowIconRequests).toBe(true);
});

test("reopening a folder ignores stale labels and an offline refresh preserves the checked list", async () => {
  const frame = frames();
  const list = new InstalledContent("a", "mod", null);
  const first = Promise.withResolvers<Record<string, { title: string; iconUrl: string | null }>>();
  vi.mocked(api.installedContent).mockResolvedValue([identified]);
  vi.mocked(api.refreshInstalledLabels)
    .mockReturnValueOnce(first.promise)
    .mockRejectedValueOnce("offline");
  await list.load();
  frame();
  frame();
  await list.load();
  first.resolve({ abc: { title: "Wrong", iconUrl: null } });
  await Promise.resolve();
  expect(list.allowIconRequests).toBe(false);
  frame();
  frame();
  await Promise.resolve();
  expect(list.allowIconRequests).toBe(true);
  expect(list.files).toEqual([identified]);
  expect(list.error).toBeNull();
  expect(list.canEdit).toBe(true);
});
