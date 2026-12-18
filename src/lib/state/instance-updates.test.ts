import { beforeEach, expect, test, vi } from "vitest";
import { api, type InstalledFile, type Instance, type PackVersion } from "#lib/api.ts";
import { ContentPreviews, InstalledContent } from "./installed-content.svelte.ts";
import { InstanceUpdates } from "./instance-updates.svelte.ts";
import { updatePack } from "./instances.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: {
    countContentUpdates: vi.fn(),
    installedContent: vi.fn(),
    loaderVersions: vi.fn(),
    modpackVersions: vi.fn(),
    changeLoaderBuild: vi.fn(),
    updateContent: vi.fn(),
  },
}));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/errors.ts", () => ({ describeError: () => "failed" }));
vi.mock("./content-watch.ts", () => ({ watchFolder: () => () => {} }));
vi.mock("./instances.svelte.ts", () => ({
  updatePack: vi.fn(),
  prepare: vi.fn(),
  isPreparing: () => false,
  replaceInstance: vi.fn(),
}));

const vanilla = { id: "test", version: "1.21.4", loader: null, pack: null } as Instance;
const modded = { ...vanilla, loader: { loader: "fabric", version: "1" } } as Instance;

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.countContentUpdates).mockResolvedValue(0);
  vi.mocked(api.loaderVersions).mockResolvedValue([]);
  vi.mocked(api.modpackVersions).mockResolvedValue([]);
});

test("a failed check stays visible until a successful retry", async () => {
  const state = new InstanceUpdates();
  vi.mocked(api.countContentUpdates).mockRejectedValueOnce(new Error("offline"));
  await state.check(vanilla);
  expect(state.checkFailed).toBe(true);
  expect(state.visible(vanilla.id, false)).toBe(true);
  await state.check(vanilla);
  expect(state.checkFailed).toBe(false);
  expect(state.found).toBe(false);
  expect(state.visible(vanilla.id, false)).toBe(false);
  expect(state.visible(vanilla.id, true)).toBe(true);
});

test("partly successful checks keep available updates and report missing results", async () => {
  const state = new InstanceUpdates();
  vi.mocked(api.loaderVersions).mockRejectedValueOnce(new Error());
  vi.mocked(api.countContentUpdates).mockResolvedValueOnce(1);
  await state.check(modded);
  expect(state.checkFailed).toBe(true);
  expect(state.pending).toEqual(["mod"]);
  expect(state.chosen).toBe(true);
});

test("a stale failure cannot replace the new instance's results", async () => {
  const state = new InstanceUpdates();
  const late = Promise.withResolvers<number>();
  vi.mocked(api.countContentUpdates).mockReturnValueOnce(late.promise).mockResolvedValueOnce(1);
  const check = state.check(vanilla);
  await state.check({ ...vanilla, id: "second" });
  late.reject(new Error());
  await check;
  expect(state.checkFailed).toBe(false);
  expect(state.pending).toEqual(["resourcePack"]);
});

test("a navigation during an update cannot start more operations on either instance", async () => {
  const state = new InstanceUpdates();
  const late = Promise.withResolvers<number>();
  const onupdated = vi.fn();
  vi.mocked(api.countContentUpdates).mockResolvedValue(1);
  vi.mocked(api.updateContent).mockReturnValueOnce(late.promise);
  await state.check(modded);
  const saving = state.apply(modded, onupdated);
  await state.check({ ...vanilla, id: "next" });
  late.resolve(1);
  await saving;
  expect(api.updateContent).toHaveBeenCalledExactlyOnceWith("test", "mod", null);
  expect(onupdated).not.toHaveBeenCalled();
});

test("switching packs does not install builds selected for the previous release", async () => {
  const state = new InstanceUpdates();
  const instance = {
    ...modded,
    pack: { source: "modrinth", projectId: "pack", versionId: "v1", versionName: "One" },
  } as Instance;
  vi.mocked(api.modpackVersions).mockResolvedValue([{ id: "v2", release: true } as PackVersion]);
  vi.mocked(api.countContentUpdates).mockResolvedValue(1);
  vi.mocked(api.loaderVersions).mockResolvedValue([
    { version: "2", stable: true, recommended: true },
    { version: "1", stable: true, recommended: false },
  ]);
  await state.check(instance);
  expect(state.loaderTarget).toBe("2");
  expect(state.skipped.pack).toBe(true);
  state.skipped.pack = false;
  await state.apply(instance, vi.fn());
  expect(updatePack).toHaveBeenCalledExactlyOnceWith(instance, "v2");
  expect(api.updateContent).not.toHaveBeenCalled();
  expect(api.changeLoaderBuild).not.toHaveBeenCalled();
});

test("opening a pack prepares neighbouring folders without extra scans or authorising edits", async () => {
  const previews = new ContentPreviews(modded.id);
  const active = new InstalledContent(modded.id, "mod", null, previews);
  const state = new InstanceUpdates();
  const item = { fileName: "pack.zip", sha1: "abc", title: "Forest" } as InstalledFile;
  vi.mocked(api.installedContent).mockResolvedValue([]);
  vi.mocked(api.countContentUpdates).mockImplementation(async (_id, kind, _hashes, preview) => {
    preview?.(kind === "resourcePack" ? [item] : []);
    return 0;
  });
  await Promise.all([state.check(modded, active), active.load()]);
  const packs = new InstalledContent(modded.id, "resourcePack", null, previews);
  expect(packs.visibleFiles?.[0].title).toBe("Forest");
  expect(packs.canEdit).toBe(false);
  expect(new InstalledContent(modded.id, "shaderPack", null, previews).visibleFiles).toEqual([]);
  expect(api.installedContent).toHaveBeenCalledTimes(1);
  expect(api.countContentUpdates).toHaveBeenCalledTimes(3);
  expect(api.countContentUpdates).toHaveBeenLastCalledWith("test", "mod", []);
});

test("the summary waits for checked files only in the open folder", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(modded.id, "mod", null);
  const scan = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(scan.promise);
  const check = state.check(modded, list);
  const read = list.load();
  vi.mocked(api.installedContent).mock.calls[0][3]([{ sha1: "preview" } as InstalledFile]);
  expect(vi.mocked(api.countContentUpdates).mock.calls).toEqual([
    ["test", "resourcePack", null],
    ["test", "shaderPack", null],
  ]);
  vi.mocked(api.countContentUpdates).mockResolvedValueOnce(2);
  scan.resolve([{ sha1: "checked" } as InstalledFile]);
  await Promise.all([check, read]);
  expect(api.installedContent).toHaveBeenCalledTimes(1);
  expect(api.countContentUpdates).toHaveBeenLastCalledWith("test", "mod", ["checked"]);
  expect(state.counts).toEqual({ mod: 2, resourcePack: 0, shaderPack: 0 });
  expect(state.checkFailed).toBe(false);
  await state.apply(modded, vi.fn());
  expect(api.updateContent).toHaveBeenCalledExactlyOnceWith("test", "mod", null);
});

test("a failed opening scan does not start another scan or claim the folder is current", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(vanilla.id, "resourcePack", null);
  vi.mocked(api.installedContent).mockRejectedValueOnce(new Error("unreadable"));
  await Promise.all([state.check(vanilla, list), list.load()]);
  expect(api.countContentUpdates).not.toHaveBeenCalled();
  expect(state.checkFailed).toBe(true);
  await state.check(vanilla);
  expect(api.countContentUpdates).toHaveBeenCalledExactlyOnceWith("test", "resourcePack", null);
  expect(state.checkFailed).toBe(false);
});

test("an incomplete lookup leaves the summary retryable even with local rows", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(vanilla.id, "resourcePack", null);
  vi.mocked(api.installedContent).mockResolvedValueOnce([{ sha1: "offline" } as InstalledFile]);
  vi.mocked(api.countContentUpdates).mockResolvedValueOnce(null);
  await Promise.all([state.check(vanilla, list), list.load()]);
  expect(list.canEdit).toBe(true);
  expect(state.checkFailed).toBe(true);
  expect(state.counts.resourcePack).toBeUndefined();
  expect(state.visible(vanilla.id, false)).toBe(true);
});

test("switching instances while waiting for the list cancels the old count", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(vanilla.id, "resourcePack", null);
  const first = state.check(vanilla, list);
  await state.check({ ...vanilla, id: "next" }, list);
  vi.mocked(api.installedContent).mockResolvedValueOnce([]);
  await Promise.all([list.load(), first]);
  expect(api.countContentUpdates).toHaveBeenCalledExactlyOnceWith("next", "resourcePack", null);
  expect(state.checkFailed).toBe(false);
});

test("switching tabs keeps the running scan for the summary without updating the old list", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(vanilla.id, "resourcePack", null);
  const scan = Promise.withResolvers<InstalledFile[]>();
  vi.mocked(api.installedContent).mockReturnValueOnce(scan.promise);
  const stop = list.watch();
  const check = state.check(vanilla, list);
  const read = list.load();
  stop();
  scan.resolve([{ sha1: "finished" } as InstalledFile]);
  await Promise.all([check, read]);
  expect(list.files).toBeNull();
  expect(api.countContentUpdates).toHaveBeenCalledExactlyOnceWith("test", "resourcePack", [
    "finished",
  ]);
});

test("leaving before the watcher connects lets the summary read the folder itself", async () => {
  const state = new InstanceUpdates();
  const list = new InstalledContent(vanilla.id, "resourcePack", null);
  const stop = list.watch();
  const check = state.check(vanilla, list);
  stop();
  await check;
  expect(state.checking).toBe(false);
  expect(api.installedContent).not.toHaveBeenCalled();
  expect(api.countContentUpdates).toHaveBeenCalledExactlyOnceWith("test", "resourcePack", null);
});
