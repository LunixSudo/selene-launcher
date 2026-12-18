import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogHit, type CatalogPage, type InstallPreview } from "#lib/api.ts";
import { CatalogActions, IRIS } from "./catalog-actions.svelte.ts";
import { CatalogSearch } from "./catalog-search.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: {
    installedProjects: vi.fn(async () => ({})),
    previewInstall: vi.fn(async () => ({ mods: [], manual: [] })),
    installContent: vi.fn(async () => ({ installed: 1, manual: [] })),
    searchCatalog: vi.fn(),
    catalogCategories: vi.fn(),
    removeContent: vi.fn(),
  },
}));

function hit(id: string): CatalogHit {
  return {
    source: "modrinth",
    id,
    title: id,
    description: "",
    author: "",
    iconUrl: null,
    downloads: 0,
    pageUrl: "",
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

const target = { id: "demo", version: "1.21.4", loader: null };

test("only typing delays a catalog request", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValue({ hits: [hit("one")], hasMore: false });
  const search = new CatalogSearch();
  const leave = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(0);
  expect(fetch).toHaveBeenCalledOnce();
  leave();

  search.query = "s";
  const cancel = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(200);
  cancel();
  search.query = "sky";
  const switchKind = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(299);
  expect(fetch).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(1);
  expect(fetch).toHaveBeenCalledTimes(2);
  switchKind();

  search.schedule(target, "resourcePack");
  expect(search.hits).toEqual([]);
  await vi.advanceTimersByTimeAsync(0);
  expect(fetch).toHaveBeenLastCalledWith(
    "demo",
    "resourcePack",
    "modrinth",
    "sky",
    [],
    "relevance",
    0,
  );
});

test("old results cannot replace a new search during the typing delay", async () => {
  const old = Promise.withResolvers<CatalogPage>();
  vi.mocked(api.searchCatalog)
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce({ hits: [hit("new")], hasMore: false });
  const search = new CatalogSearch();
  const cancel = search.schedule({ ...target, id: "a" }, "mod");
  await vi.runAllTimersAsync();
  cancel();
  search.query = "new";
  search.schedule({ ...target, id: "b" }, "mod");
  old.resolve({ hits: [hit("old")], hasMore: true });
  await old.promise;
  expect(search.hits).toEqual([]);
  expect(search.loading).toBe(true);
  await vi.runAllTimersAsync();
  expect(search.hits).toEqual([hit("new")]);
  expect(search.hasMore).toBe(false);
});

test("a repeated scroll event loads one page and skips overlapping entries", async () => {
  vi.mocked(api.searchCatalog)
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("one"), hit("two")], hasMore: false });
  const search = new CatalogSearch();
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  await Promise.all([search.more(), search.more()]);
  expect(api.searchCatalog).toHaveBeenCalledTimes(2);
  expect(search.hits.map((item) => item.id)).toEqual(["one", "two"]);
});

test("leaving a world during a preview cancels its automatic install", async () => {
  const plan = Promise.withResolvers<InstallPreview>();
  vi.mocked(api.previewInstall).mockReturnValueOnce(plan.promise);
  const old = new CatalogActions("demo", "dataPack", "A", vi.fn(), "modrinth");
  await old.refresh();
  const pending = old.requestInstall(hit("old"));
  old.dispose();
  const active = new CatalogActions("demo", "dataPack", "B", vi.fn(), "modrinth");
  await active.refresh();
  await active.requestInstall(hit("new"));
  plan.resolve({ mods: [], manual: [] });
  await pending;
  expect(api.installContent).toHaveBeenCalledTimes(1);
  expect(api.installContent).toHaveBeenCalledWith("demo", "dataPack", "B", [
    { source: "modrinth", id: "new" },
  ]);
});

test("confirmation keeps the original project and can only be applied once", async () => {
  const changed = vi.fn();
  const actions = new CatalogActions("demo", "mod", null, changed, "modrinth");
  await actions.refresh();
  vi.mocked(api.previewInstall).mockResolvedValueOnce({
    mods: [{ title: "Library", requested: false }],
    manual: [],
  });
  await actions.requestInstall(hit("one"));
  await actions.requestInstall(hit("two"));
  expect(actions.confirming).toBe(true);
  expect(api.installContent).not.toHaveBeenCalled();
  await Promise.all([actions.install(), actions.install()]);
  expect(api.installContent).toHaveBeenCalledTimes(1);
  expect(api.installContent).toHaveBeenCalledWith("demo", "mod", null, [
    { source: "modrinth", id: "one" },
  ]);
  expect(changed).toHaveBeenCalledTimes(1);
});

test("no world means no data pack preview or download", async () => {
  const actions = new CatalogActions("demo", "dataPack", null, vi.fn(), "modrinth");
  await actions.refresh();
  expect(api.installedProjects).not.toHaveBeenCalled();
  await actions.requestInstall(hit("one"));
  expect(api.previewInstall).not.toHaveBeenCalled();
  expect(api.installContent).not.toHaveBeenCalled();
});

test("installing Iris refreshes the shader and mod lists exactly once", async () => {
  const actions = new CatalogActions("demo", "shaderPack", null, vi.fn(), "curseforge");
  await actions.refresh();
  vi.clearAllMocks();
  await actions.requestInstall(IRIS, "mod");
  expect(api.installContent).toHaveBeenCalledWith("demo", "mod", null, [IRIS]);
  expect(api.installedProjects).toHaveBeenCalledTimes(2);
  expect(api.installedProjects).toHaveBeenCalledWith("demo", "shaderPack", null, "curseforge");
  expect(api.installedProjects).toHaveBeenCalledWith("demo", "mod", null, "modrinth");
});

test("the newest installed-file snapshot wins even when responses arrive in reverse order", async () => {
  const stale = Promise.withResolvers<Record<string, string>>();
  vi.mocked(api.installedProjects)
    .mockReturnValueOnce(stale.promise)
    .mockResolvedValueOnce({ "modrinth:one": "current.jar" });
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  const old = actions.refresh();
  await actions.refresh();
  stale.resolve({ "modrinth:one": "old.jar" });
  await old;
  await actions.remove(hit("one"));
  expect(api.removeContent).toHaveBeenCalledWith("demo", "mod", null, "current.jar");
});

test("a missing or failed snapshot never authorizes installation or removal", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  const item = hit("one");
  const read = Promise.withResolvers<Record<string, string>>();
  vi.mocked(api.installedProjects).mockReturnValueOnce(read.promise);
  const pending = actions.refresh();
  await actions.requestInstall(item);
  read.reject("offline");
  await pending;
  expect(actions.snapshotError).toBe("offline");
  await actions.requestInstall(item);
  await actions.remove(item);
  expect(api.previewInstall).not.toHaveBeenCalled();
  expect(api.removeContent).not.toHaveBeenCalled();
  vi.mocked(api.installedProjects).mockResolvedValueOnce({ "modrinth:one": "one.jar" });
  await actions.readInstalled();
  expect(actions.snapshotError).toBe("");
  expect(actions.status(item)).toBe("done");
  await actions.requestInstall(item);
  expect(api.previewInstall).not.toHaveBeenCalled();
  await actions.remove(item);
  expect(api.removeContent).toHaveBeenCalledWith("demo", "mod", null, "one.jar");
});

test("retrying a failed post-install read does not install twice", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  vi.mocked(api.installedProjects).mockRejectedValueOnce("busy");
  await actions.requestInstall(hit("one"));
  expect(actions.snapshotError).toBe("busy");
  expect(actions.canChange).toBe(false);
  await actions.requestInstall(hit("one"));
  await actions.readInstalled();
  expect(actions.canChange).toBe(true);
  expect(api.installContent).toHaveBeenCalledOnce();
});

test("an Iris lookup failure does not block the other shader catalog", async () => {
  const actions = new CatalogActions("demo", "shaderPack", null, vi.fn(), "curseforge");
  vi.mocked(api.installedProjects).mockRejectedValueOnce("offline");
  await actions.refresh();
  expect(actions.canChange).toBe(true);
  expect(actions.irisError).toBe("offline");
  expect(actions.hasIris).toBeNull();
  await actions.requestInstall(IRIS, "mod");
  expect(api.previewInstall).not.toHaveBeenCalled();
  await actions.checkIris();
  expect(actions.irisError).toBe("");
  expect(actions.hasIris).toBe(false);
  expect(api.installedProjects).toHaveBeenCalledTimes(3);
});
