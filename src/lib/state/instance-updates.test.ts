import { beforeEach, expect, test, vi } from "vitest";
import { api, type ContentUpdate, type Instance, type PackVersion } from "#lib/api.ts";
import { InstanceUpdates } from "./instance-updates.svelte.ts";
import { updatePack } from "./instances.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: {
    checkUpdates: vi.fn(),
    loaderVersions: vi.fn(),
    modpackVersions: vi.fn(),
    changeLoaderBuild: vi.fn(),
    updateContent: vi.fn(),
  },
}));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/errors.ts", () => ({ describeError: () => "failed" }));
vi.mock("./instances.svelte.ts", () => ({
  updatePack: vi.fn(),
  prepare: vi.fn(),
  isPreparing: () => false,
  replaceInstance: vi.fn(),
}));

const vanilla = { id: "test", version: "1.21.4", loader: null, pack: null } as Instance;
const modded = { ...vanilla, loader: { loader: "fabric", version: "1" } } as Instance;
const update = {} as ContentUpdate;

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.checkUpdates).mockResolvedValue([]);
  vi.mocked(api.loaderVersions).mockResolvedValue([]);
  vi.mocked(api.modpackVersions).mockResolvedValue([]);
});

test("a failed check stays visible until a successful retry", async () => {
  const state = new InstanceUpdates();
  vi.mocked(api.checkUpdates).mockRejectedValueOnce(new Error("offline"));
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
  vi.mocked(api.checkUpdates).mockResolvedValueOnce([update]);
  await state.check(modded);
  expect(state.checkFailed).toBe(true);
  expect(state.pending).toEqual(["mod"]);
  expect(state.chosen).toBe(true);
});

test("a stale failure cannot replace the new instance's results", async () => {
  const state = new InstanceUpdates();
  const late = Promise.withResolvers<ContentUpdate[]>();
  vi.mocked(api.checkUpdates).mockReturnValueOnce(late.promise).mockResolvedValueOnce([update]);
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
  vi.mocked(api.checkUpdates).mockResolvedValue([update]);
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
  vi.mocked(api.checkUpdates).mockResolvedValue([update]);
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
