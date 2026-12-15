import { beforeEach, expect, test, vi } from "vitest";
import { api, type ContentUpdate, type InstalledFile } from "#lib/api.ts";
import { InstalledContent } from "./installed-content.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: {
    installedContent: vi.fn(),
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

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.installedContent).mockResolvedValue([file]);
  vi.mocked(api.checkUpdates).mockResolvedValue([update]);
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
  vi.mocked(api.updateContent).mockRejectedValueOnce("offline").mockResolvedValueOnce(1);
  expect(await list.updateAll()).toBe(0);
  expect(list.error).toBe("offline");
  expect(list.updates).toEqual([update]);
  expect(await Promise.all([list.updateAll(), list.updateAll()])).toEqual([1, 0]);
  expect(api.updateContent).toHaveBeenCalledTimes(2);
  expect(list.error).toBeNull();
  expect(list.updates).toEqual([]);
});

test("a failed removal leaves the original data and can be retried", async () => {
  const list = new InstalledContent("a", "dataPack", "world");
  await list.load();
  vi.mocked(api.removeContent).mockRejectedValueOnce("locked");
  await list.remove(file);
  expect(list.error).toBe("locked");
  expect(list.files).toEqual([file]);
  vi.mocked(api.installedContent).mockResolvedValueOnce([]);
  await list.remove(file);
  expect(api.removeContent).toHaveBeenCalledWith("a", "dataPack", "world", "pack.zip");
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
  expect(api.installedContent).toHaveBeenLastCalledWith("a", "dataPack", "one");
});
