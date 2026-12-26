import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  type AddonFileRef,
  api,
  type CatalogHit,
  type CatalogPage,
  type InstallPreview,
  type InstallResult,
} from "#lib/api.ts";
import { CatalogActions, IRIS } from "./catalog-actions.svelte.ts";
import { clearCatalogCache } from "./catalog-cache.ts";
import { CatalogSearch } from "./catalog-search.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: {
    installedProjects: vi.fn(async () => ({})),
    previewInstall: vi.fn(async (_id, _kind, _world, _items, queued) => ({
      ticket: queued ? null : 7,
      mods: [],
      manual: [],
    })),
    installPlannedContent: vi.fn(async () => ({ installed: 1, manual: [] })),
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

function planFor(
  id: string,
  dependencies: string[],
  ticket: number | null,
  revision = "",
): InstallPreview {
  return {
    ticket,
    mods: [id, ...dependencies].map((project) => ({
      project: { source: "modrinth", id: project },
      title: project,
      kind: "mod",
      sha1: project + revision,
      requested: id === project,
    })),
    manual: [],
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  vi.useFakeTimers();
});

afterEach(() => {
  clearCatalogCache();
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

test("a superseded typing timer cannot restart loading after another search", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValue({ hits: [hit("new")], hasMore: false });
  const search = new CatalogSearch();
  search.query = "old";
  search.schedule(target, "mod");
  search.query = "";
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.loading).toBe(false);
  expect(fetch).toHaveBeenCalledOnce();
  expect(search.hits).toEqual([hit("new")]);
});

test("a duplicate or empty page does not strand later projects below the scroll sentinel", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockResolvedValueOnce({ hits: [], hasMore: true })
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ hits: [hit("two")], hasMore: false });
  const search = new CatalogSearch();
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  await search.more();
  expect(search.error).toBe("offline");
  expect(search.hits).toEqual([hit("one")]);
  await search.retry();
  expect(fetch.mock.calls.map((call) => call[6])).toEqual([0, 1, 2, 3, 3]);
  expect(search.hits).toEqual([hit("one"), hit("two")]);
  expect(search.hasMore).toBe(false);
});

test("a provider repeating the same page cannot trigger unbounded lookups", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValue({ hits: [hit("one")], hasMore: true });
  const search = new CatalogSearch();
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  await search.more();
  expect(search.hasMore).toBe(false);
  expect(search.hits).toEqual([hit("one")]);
  expect(fetch).toHaveBeenCalledTimes(4);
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
  plan.resolve({ ticket: 7, mods: [], manual: [] });
  await pending;
  expect(api.installPlannedContent).toHaveBeenCalledTimes(1);
  expect(api.installPlannedContent).toHaveBeenCalledWith(
    "demo",
    "dataPack",
    "B",
    [{ source: "modrinth", id: "new" }],
    7,
  );
});

test("confirmation keeps the original project and can only be applied once", async () => {
  const changed = vi.fn();
  const actions = new CatalogActions("demo", "mod", null, changed, "modrinth");
  await actions.refresh();
  vi.mocked(api.previewInstall).mockResolvedValueOnce(planFor("one", ["library"], 7));
  await actions.requestInstall(hit("one"));
  await actions.requestInstall(hit("two"));
  expect(actions.queue.preview).not.toBeNull();
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  await Promise.all([actions.queue.install(), actions.queue.install()]);
  expect(api.installPlannedContent).toHaveBeenCalledTimes(1);
  expect(api.installPlannedContent).toHaveBeenCalledWith(
    "demo",
    "mod",
    null,
    [{ source: "modrinth", id: "one" }],
    7,
  );
  expect(changed).toHaveBeenCalledTimes(1);
});

test("the catalog accepts distinct clicks during preview, transfer and refresh, serializing writes", async () => {
  const plan = Promise.withResolvers<InstallPreview>();
  const transfer = Promise.withResolvers<InstallResult>();
  const read = Promise.withResolvers<Record<string, AddonFileRef>>();
  const changed = vi.fn();
  const actions = new CatalogActions("demo", "mod", null, changed, "modrinth");
  await actions.refresh();
  vi.mocked(api.previewInstall).mockReturnValueOnce(plan.promise);
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  vi.mocked(api.installedProjects).mockReturnValueOnce(read.promise);
  const first = actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("two"));
  void actions.requestInstall(hit("two"));
  expect(actions.status(hit("one"))).toBe("checking");
  expect(actions.status(hit("two"))).toBe("checking");
  expect(api.previewInstall).toHaveBeenCalledTimes(2);
  plan.resolve({ ticket: 7, mods: [], manual: [] });
  await vi.advanceTimersByTimeAsync(0);
  expect(actions.canChange).toBe(true);
  void actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("three"));
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  transfer.resolve({ installed: 1, manual: [] });
  await vi.advanceTimersByTimeAsync(0);
  expect(actions.reading).toBe(false);
  void actions.requestInstall(hit("four"));
  expect(actions.status(hit("four"))).toBe("checking");
  expect(api.previewInstall).toHaveBeenCalledTimes(4);
  read.resolve({ "modrinth:two": { fileName: "dependency.jar", sha1: "abc" } });
  await first;
  expect(vi.mocked(api.installPlannedContent).mock.calls.map((args) => args[3][0]?.id)).toEqual([
    "one",
    "three",
    "four",
  ]);
  expect(changed).toHaveBeenCalledTimes(3);
  expect(actions.status(hit("four"))).toBeUndefined();
});

test("a later selection asks about its dependencies during the first download and can be declined", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const transfer = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  const first = actions.requestInstall(hit("one"));
  await vi.advanceTimersByTimeAsync(0);
  vi.mocked(api.previewInstall).mockResolvedValueOnce(planFor("two", ["library"], null));
  await actions.requestInstall(hit("two"));
  expect(actions.queue.preview?.mods.map((file) => file.title)).toEqual(["two", "library"]);
  expect(actions.status(hit("library"))).toBe("queued");
  expect(actions.queue.dependencyOf(hit("library"))).toBe("two");
  await actions.queue.cancelInstall();
  expect(actions.status(hit("library"))).toBeUndefined();
  expect(actions.status(hit("two"))).toBeUndefined();
  transfer.resolve({ installed: 1, manual: [] });
  await first;
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
});

test("shared dependencies are reserved by project, approved once, and excluded from later dialogs", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const transfer = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  vi.mocked(api.previewInstall).mockImplementation(
    async (_id, _kind, _world, [item = hit("missing")], queued) =>
      planFor(
        item.id,
        item.id === "one" ? ["a", "b"] : item.id === "two" ? ["b", "c"] : ["a"],
        queued ? null : 9,
      ),
  );
  await actions.requestInstall(hit("one"));
  const writing = actions.queue.install();
  await actions.requestInstall(hit("b"));
  expect(api.previewInstall).toHaveBeenCalledOnce();
  expect(actions.status(hit("b"))).toBe("busy");
  expect(actions.status({ ...hit("b"), source: "curseforge" })).toBeUndefined();
  await actions.requestInstall(hit("two"));
  expect(actions.queue.preview?.mods.map((file) => file.title)).toEqual(["two", "c"]);
  await actions.queue.install();
  expect(actions.status(hit("c"))).toBe("queued");
  await actions.requestInstall(hit("c"));
  await actions.requestInstall(hit("three"));
  expect(actions.queue.preview).toBeNull();
  expect(api.previewInstall).toHaveBeenCalledTimes(3);
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  transfer.resolve({ installed: 3, manual: [] });
  await writing;
  expect(vi.mocked(api.installPlannedContent).mock.calls.map((args) => args[3][0]?.id)).toEqual([
    "one",
    "two",
    "three",
  ]);
  expect(actions.status(hit("c"))).toBeUndefined();
  await actions.requestInstall(hit("fresh"));
  expect(actions.queue.preview).not.toBeNull();
});

test("previews may arrive out of order without duplicating a prompt or sharing a declined plan", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const slow = Promise.withResolvers<InstallPreview>();
  vi.mocked(api.previewInstall)
    .mockReturnValueOnce(slow.promise)
    .mockResolvedValueOnce(planFor("two", ["shared"], null))
    .mockResolvedValueOnce(planFor("two", ["shared"], 45));
  const first = actions.requestInstall(hit("one"));
  await actions.requestInstall(hit("two"));
  expect(actions.queue.preview).toBeNull();
  expect(actions.status(hit("shared"))).toBe("queued");
  slow.resolve(planFor("one", ["shared"], 44));
  await first;
  expect(actions.queue.preview?.mods[0]?.title).toBe("one");
  await actions.queue.cancelInstall();
  expect(actions.queue.preview?.mods.map((m) => m.title)).toEqual(["two", "shared"]);
  await actions.queue.install();
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(api.installPlannedContent).toHaveBeenCalledWith(
    "demo",
    "mod",
    null,
    [{ source: "modrinth", id: "two" }],
    45,
  );
});

test("a changed file requires a new decision, including after a ticket expires", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const replacement = planFor("one", ["library"], 18, "-v2");
  vi.mocked(api.previewInstall)
    .mockResolvedValueOnce(planFor("one", ["library"], 17))
    .mockResolvedValueOnce(replacement);
  vi.mocked(api.installPlannedContent).mockResolvedValueOnce(null);
  await actions.requestInstall(hit("one"));
  await actions.queue.install();
  expect(actions.queue.preview?.mods[1]?.sha1).toBe("library-v2");
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  await actions.queue.install();
  expect(vi.mocked(api.installPlannedContent).mock.calls.map((args) => args[4])).toEqual([17, 18]);
});

test("a failed owner leaves an approved shared file available to the next queued install", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const transfer = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  vi.mocked(api.previewInstall).mockImplementation(
    async (_id, _kind, _world, [item = hit("missing")], queued) =>
      planFor(item.id, ["shared"], queued ? null : 8),
  );
  await actions.requestInstall(hit("one"));
  const writing = actions.queue.install();
  await actions.requestInstall(hit("two"));
  expect(actions.queue.preview).toBeNull();
  transfer.reject("offline");
  await writing;
  expect(api.installPlannedContent).toHaveBeenCalledTimes(2);
  expect(actions.error).toContain("one");
  expect(actions.status(hit("shared"))).toBeUndefined();
});

test("a failed request does not discard later installs or earlier manual download links", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const link = { title: "Manual", url: "https://example.com/manual" };
  vi.mocked(api.installPlannedContent)
    .mockResolvedValueOnce({ installed: 1, manual: [link] })
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ installed: 1, manual: [] });
  const first = actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("two"));
  void actions.requestInstall(hit("three"));
  await first;
  expect(api.installPlannedContent).toHaveBeenCalledTimes(3);
  expect(actions.error).toContain("offline");
  expect(actions.manual).toEqual([link]);
  expect(actions.canChange).toBe(true);
});

test("a departing catalog discards queued edits without changing another world", async () => {
  const transfer = Promise.withResolvers<InstallResult>();
  const actions = new CatalogActions("demo", "dataPack", "original", vi.fn(), "modrinth");
  await actions.refresh();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  const first = actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("two"));
  await vi.advanceTimersByTimeAsync(0);
  actions.dispose();
  transfer.resolve({ installed: 1, manual: [] });
  await first;
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(api.installPlannedContent).toHaveBeenCalledWith(
    "demo",
    "dataPack",
    "original",
    [{ source: "modrinth", id: "one" }],
    7,
  );
  expect(actions.status(hit("two"))).toBeUndefined();
});

test("a new file lock blocks late previews and confirmations before they can write", async () => {
  let locked = false;
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth", () => locked);
  await actions.refresh();
  const first = actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("two"));
  locked = true;
  await first;
  expect(actions.status(hit("two"))).toBeUndefined();
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  locked = false;
  vi.mocked(api.previewInstall).mockResolvedValueOnce(planFor("one", ["library"], 7));
  await actions.requestInstall(hit("one"));
  locked = true;
  await actions.queue.install();
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  expect(actions.status(hit("one"))).toBeUndefined();
});

test("data on disk must be known before processing the queue or authorizing removal", async () => {
  const item = hit("old");
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  vi.mocked(api.installedProjects)
    .mockResolvedValueOnce({
      "modrinth:old": { fileName: "old.jar", sha1: "abc" },
    })
    .mockRejectedValueOnce("read failed");
  await actions.refresh();
  const first = actions.requestInstall(hit("one"));
  void actions.requestInstall(hit("two"));
  actions.askRemove(item);
  expect(actions.removing).toBeNull();
  await first;
  expect(actions.snapshotError).toBe("read failed");
  expect(actions.canChange).toBe(false);
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  await actions.readInstalled();
  expect(actions.canChange).toBe(true);
  expect(actions.status(hit("two"))).toBeUndefined();
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
});

test("a queued Iris install keeps its mod target even inside the CurseForge shader catalog", async () => {
  const actions = new CatalogActions("demo", "shaderPack", null, vi.fn(), "curseforge");
  await actions.refresh();
  const first = actions.requestInstall({ source: "curseforge", id: "42" });
  void actions.requestInstall(IRIS, "mod");
  void actions.requestInstall(IRIS, "mod");
  void actions.requestInstall(hit("wrong-source"));
  expect(actions.status(IRIS)).toBe("checking");
  await first;
  expect(api.installPlannedContent).toHaveBeenCalledTimes(2);
  expect(api.installPlannedContent).toHaveBeenNthCalledWith(
    1,
    "demo",
    "shaderPack",
    null,
    [{ source: "curseforge", id: "42" }],
    7,
  );
  expect(api.installPlannedContent).toHaveBeenLastCalledWith("demo", "mod", null, [IRIS], 7);
});

test("no world means no data pack preview or download", async () => {
  const actions = new CatalogActions("demo", "dataPack", null, vi.fn(), "modrinth");
  await actions.refresh();
  expect(api.installedProjects).not.toHaveBeenCalled();
  await actions.requestInstall(hit("one"));
  expect(api.previewInstall).not.toHaveBeenCalled();
  expect(api.installPlannedContent).not.toHaveBeenCalled();
});

test("installing Iris refreshes the shader and mod lists exactly once", async () => {
  const actions = new CatalogActions("demo", "shaderPack", null, vi.fn(), "curseforge");
  await actions.refresh();
  vi.clearAllMocks();
  await actions.requestInstall(IRIS, "mod");
  expect(api.installPlannedContent).toHaveBeenCalledWith("demo", "mod", null, [IRIS], 7);
  expect(api.installedProjects).toHaveBeenCalledTimes(2);
  expect(api.installedProjects).toHaveBeenCalledWith("demo", "shaderPack", null, "curseforge");
  expect(api.installedProjects).toHaveBeenCalledWith("demo", "mod", null, "modrinth");
});

test("the newest installed-file snapshot wins even when responses arrive in reverse order", async () => {
  const stale = Promise.withResolvers<Record<string, AddonFileRef>>();
  const current = { fileName: "current.jar", sha1: "abc" };
  vi.mocked(api.installedProjects)
    .mockReturnValueOnce(stale.promise)
    .mockResolvedValueOnce({ "modrinth:one": current });
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  const old = actions.refresh();
  await actions.refresh();
  stale.resolve({ "modrinth:one": { fileName: "old.jar", sha1: "old" } });
  await old;
  actions.askRemove(hit("one"));
  await actions.remove();
  expect(api.removeContent).toHaveBeenCalledWith("demo", "mod", null, current);
});

test("a removal confirmation never switches to a later file or runs twice", async () => {
  const selected = { fileName: "one.jar", sha1: "abc" };
  vi.mocked(api.installedProjects)
    .mockResolvedValueOnce({ "modrinth:one": selected })
    .mockResolvedValueOnce({ "modrinth:one": { fileName: "two.jar", sha1: "def" } });
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  await actions.remove();
  expect(api.removeContent).not.toHaveBeenCalled();
  actions.askRemove(hit("one"));
  await actions.refresh();
  await Promise.all([actions.remove(), actions.remove()]);
  expect(api.removeContent).toHaveBeenCalledTimes(1);
  expect(api.removeContent).toHaveBeenCalledWith("demo", "mod", null, selected);
});

test("a missing or failed snapshot never authorizes installation or removal", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  const item = hit("one");
  const read = Promise.withResolvers<Record<string, AddonFileRef>>();
  vi.mocked(api.installedProjects).mockReturnValueOnce(read.promise);
  const pending = actions.refresh();
  await actions.requestInstall(item);
  read.reject("offline");
  await pending;
  expect(actions.snapshotError).toBe("offline");
  await actions.requestInstall(item);
  actions.askRemove(item);
  await actions.remove();
  expect(api.previewInstall).not.toHaveBeenCalled();
  expect(api.removeContent).not.toHaveBeenCalled();
  const file = { fileName: "one.jar", sha1: "hash" };
  vi.mocked(api.installedProjects).mockResolvedValueOnce({ "modrinth:one": file });
  await actions.readInstalled();
  expect(actions.snapshotError).toBe("");
  expect(actions.status(item)).toBe("done");
  await actions.requestInstall(item);
  expect(api.previewInstall).not.toHaveBeenCalled();
  actions.askRemove(item);
  await actions.remove();
  expect(api.removeContent).toHaveBeenCalledWith("demo", "mod", null, file);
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
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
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

test("switching tabs or providers keeps the original queue, project identity and destination", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const first = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(first.promise);
  vi.mocked(api.previewInstall).mockResolvedValueOnce(planFor("a", ["shared"], 9));
  await actions.requestInstall(hit("a"));
  const writing = actions.queue.install();
  await actions.requestInstall(hit("b"));
  actions.select("shaderPack", "curseforge", null);
  await actions.refresh();
  await actions.requestInstall({ ...hit("shared"), source: "curseforge" });
  actions.select("mod", "modrinth", null);
  await actions.refresh();
  expect(actions.status(hit("shared"))).toBe("busy");
  expect(actions.status(hit("b"))).toBe("queued");
  await actions.requestInstall(hit("shared"));
  await actions.requestInstall(hit("b"));
  first.resolve({ installed: 2, manual: [] });
  await writing;
  expect(
    vi
      .mocked(api.installPlannedContent)
      .mock.calls.map(([, kind, world, [item]]) => [kind, world, item?.source, item?.id]),
  ).toEqual([
    ["mod", null, "modrinth", "a"],
    ["mod", null, "modrinth", "b"],
    ["shaderPack", null, "curseforge", "shared"],
  ]);
});

test("changing worlds discards old data packs without dropping unrelated queue entries", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  const first = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(first.promise);
  const started = actions.requestInstall(hit("main"));
  await vi.advanceTimersByTimeAsync(0);
  actions.select("dataPack", "modrinth", "old");
  await actions.refresh();
  await actions.requestInstall(hit("old-file"));
  actions.select("resourcePack", "modrinth", null);
  await actions.refresh();
  await actions.requestInstall(hit("resources"));
  actions.select("dataPack", "modrinth", "new");
  await actions.refresh();
  expect(actions.status(hit("old-file"))).toBeUndefined();
  await actions.requestInstall(hit("new-file"));
  first.resolve({ installed: 1, manual: [] });
  await started;
  expect(
    vi
      .mocked(api.installPlannedContent)
      .mock.calls.map(([, kind, world, [item]]) => [kind, world, item?.id]),
  ).toEqual([
    ["mod", null, "main"],
    ["resourcePack", null, "resources"],
    ["dataPack", "new", "new-file"],
  ]);
});

test("an expired write for a previous world never restarts in a new one", async () => {
  const actions = new CatalogActions("demo", "dataPack", "A", vi.fn(), "modrinth");
  await actions.refresh();
  const transfer = Promise.withResolvers<null>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  const first = actions.requestInstall(hit("a"));
  await vi.advanceTimersByTimeAsync(0);
  actions.select("dataPack", "modrinth", "B");
  await actions.refresh();
  await actions.requestInstall(hit("b"));
  transfer.resolve(null);
  await first;
  expect(
    vi.mocked(api.installPlannedContent).mock.calls.map(([, , world, [item]]) => [world, item?.id]),
  ).toEqual([
    ["A", "a"],
    ["B", "b"],
  ]);
});

test("a stale dialog cannot confirm or cancel a different decision", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  vi.mocked(api.previewInstall)
    .mockResolvedValueOnce(planFor("a", ["lib"], 2))
    .mockResolvedValueOnce(planFor("b", ["lib"], 3));
  await actions.requestInstall(hit("a"));
  const previous = actions.queue.preview;
  await actions.queue.cancelInstall(previous);
  await actions.requestInstall(hit("b"));
  await actions.queue.cancelInstall(previous);
  await actions.queue.install(previous);
  expect(actions.queue.preview?.mods.map((f) => f.title)).toEqual(["b", "lib"]);
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  await actions.queue.install();
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
});

test("an unstable target stops retrying and releases its reservations", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "modrinth");
  await actions.refresh();
  vi.mocked(api.installPlannedContent).mockResolvedValue(null);
  await actions.requestInstall(hit("expired"));
  expect(api.installPlannedContent).toHaveBeenCalledTimes(3);
  expect(actions.status(hit("expired"))).toBeUndefined();
  expect(actions.error).toContain("expired");
});

test("manual dependencies keep one link and one decision per exact download", async () => {
  const actions = new CatalogActions("demo", "mod", null, vi.fn(), "curseforge");
  await actions.refresh();
  const transfer = Promise.withResolvers<InstallResult>();
  const file = {
    project: { source: "curseforge" as const, id: "90" },
    title: "shared",
    url: "https://example.com/a",
  };
  vi.mocked(api.previewInstall).mockImplementation(
    async (_instance, _kind, _world, [item], queued) => ({
      ticket: queued ? null : 7,
      mods: [],
      manual: [item?.id === "3" ? { ...file, url: "https://example.com/b" } : file],
    }),
  );
  vi.mocked(api.installPlannedContent)
    .mockReturnValueOnce(transfer.promise)
    .mockResolvedValue({ installed: 0, manual: [file] });
  await actions.requestInstall({ source: "curseforge", id: "1" });
  const writing = actions.queue.install();
  expect(actions.status(file.project)).toBe("busy");
  await actions.requestInstall(file.project);
  await actions.requestInstall({ source: "curseforge", id: "2" });
  expect(actions.queue.preview).toBeNull();
  await actions.requestInstall({ source: "curseforge", id: "3" });
  expect(actions.queue.preview?.manual[0]?.url).toBe("https://example.com/b");
  await actions.queue.cancelInstall();
  transfer.resolve({ installed: 0, manual: [file] });
  await writing;
  expect(api.installPlannedContent).toHaveBeenCalledTimes(2);
  expect(actions.manual).toEqual([file]);
});
