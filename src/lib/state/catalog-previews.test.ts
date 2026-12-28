import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogPage, type Instance, type Loader } from "#lib/api.ts";
import { clearCatalogCache } from "./catalog-cache.ts";
import { CatalogPreviews, CatalogSearch } from "./catalog-search.svelte.ts";
import { catalogs, loadCatalogs } from "./catalogs.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: { searchCatalog: vi.fn(), catalogCategories: vi.fn(), hasCurseForge: vi.fn() },
}));

const target = {
  id: "local",
  version: "1.21.4",
  loader: { loader: "fabric", version: "0.16.0" },
} satisfies Pick<Instance, "id" | "version" | "loader">;

function result(title: string, hasMore = false): CatalogPage {
  return {
    hasMore,
    hits: [
      {
        id: title,
        title,
        source: "modrinth",
        downloads: 1,
        author: "Example",
        description: "",
        pageUrl: "",
        iconUrl: null,
      },
    ],
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  catalogs.curseforge = true;
  vi.useFakeTimers();
  vi.stubGlobal("localStorage", { setItem: vi.fn() });
});

afterEach(() => {
  clearCatalogCache();
  catalogs.curseforge = false;
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

test("a build without CurseForge keeps the preferred catalog for the next launch", async () => {
  const setItem = vi.fn();
  vi.stubGlobal("window", {});
  vi.stubGlobal("localStorage", { getItem: () => "curseforge", setItem });
  vi.mocked(api.hasCurseForge).mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  vi.mocked(api.catalogCategories).mockResolvedValue([]);
  await loadCatalogs();
  const search = new CatalogSearch();
  expect(search.source).toBe("modrinth");
  search.loadCategories("mod", target.id)();
  expect(api.catalogCategories).toHaveBeenCalledWith("mod", "modrinth");
  expect(setItem).not.toHaveBeenCalled();
  await loadCatalogs();
  expect(search.source).toBe("curseforge");
  search.source = "modrinth";
  expect(setItem).toHaveBeenCalledWith("catalog-source", "modrinth");
});

test("a failed catalog check leaves Modrinth usable", async () => {
  vi.mocked(api.hasCurseForge).mockRejectedValueOnce(new Error("unavailable"));
  await loadCatalogs();
  expect(catalogs.curseforge).toBe(false);
  expect(new CatalogSearch().source).toBe("modrinth");
});

test("unsupported mod loaders fall back to Modrinth without replacing the preferred catalog", async () => {
  const setItem = vi.fn();
  vi.stubGlobal("window", {});
  vi.stubGlobal("localStorage", { getItem: () => "curseforge", setItem });
  vi.mocked(api.catalogCategories).mockResolvedValue([]);
  vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const previews = new CatalogPreviews();
  let loader: Loader | undefined = "rift";
  const search = new CatalogSearch(previews, () => loader);
  const rift = { ...target, loader: { loader, version: "d4cd7b0" } };
  await search.readCategories("mod");
  search.schedule(rift, "mod")();
  expect(api.catalogCategories).toHaveBeenCalledWith("mod", "modrinth");
  expect(api.searchCatalog).toHaveBeenCalledWith(
    "local",
    "mod",
    "modrinth",
    "",
    [],
    "relevance",
    0,
  );
  const reopened = new CatalogSearch(previews, () => loader);
  for (loader of ["rift", "ornithe", "ornithequilt", "legacyfabric", "modloader"] as const) {
    expect(reopened.allowsCurseForge).toBe(false);
    expect(reopened.source).toBe("modrinth");
  }
  for (loader of ["liteloader", "fabric", "quilt", "forge", "neoforge", undefined] as const) {
    expect(reopened.allowsCurseForge).toBe(true);
    expect(reopened.source).toBe("curseforge");
  }
  expect(setItem).not.toHaveBeenCalled();
});

test("returning to a category reuses the first page but requests the next page again", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValueOnce(result("one", true))
    .mockResolvedValueOnce(result("two"))
    .mockResolvedValueOnce(result("new second page"));
  const previews = new CatalogPreviews();
  const first = new CatalogSearch(previews);
  const leave = first.schedule(target, "mod");
  await vi.runAllTimersAsync();
  await first.more();
  leave();

  const next = new CatalogSearch(previews);
  next.schedule(target, "mod");
  await Promise.resolve();
  expect(next.loading).toBe(false);
  expect(next.hits).toEqual(result("one").hits);
  expect(next.hasMore).toBe(true);
  await next.more();
  expect(next.hits.map((hit) => hit.title)).toEqual(["one", "new second page"]);
  expect(fetch.mock.calls.map((call) => call[6])).toEqual([0, 1, 1]);
});

test("a fast return joins an unfinished lookup without updating a closed view", async () => {
  const response = Promise.withResolvers<CatalogPage>();
  const fetch = vi.mocked(api.searchCatalog).mockReturnValue(response.promise);
  const previews = new CatalogPreviews();
  const closed = new CatalogSearch(previews);
  const leave = closed.schedule(target, "mod");
  await vi.runAllTimersAsync();
  leave();
  const active = new CatalogSearch(previews);
  active.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(fetch).toHaveBeenCalledOnce();
  response.resolve(result("current"));
  await vi.runAllTimersAsync();
  expect(closed.hits).toEqual([]);
  expect(active.hits).toEqual(result("current").hits);
});

test("the instance, release, loader, category, source, filters and search must all match", async () => {
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const search = new CatalogSearch();
  async function visit(
    instance: Pick<Instance, "id" | "version" | "loader">,
    kind: "mod" | "resourcePack" = "mod",
  ) {
    const leave = search.schedule(instance, kind);
    await vi.runAllTimersAsync();
    leave();
  }
  await visit(target);
  await visit({ ...target, id: "other" });
  await visit({ ...target, version: "1.20.1" });
  await visit({ ...target, loader: { loader: "quilt", version: "0.27.0" } });
  await visit(target, "resourcePack");
  search.source = "curseforge";
  await visit(target);
  search.source = "modrinth";
  search.sort = "updated";
  await visit(target);
  search.selected = ["one", "two"];
  await visit(target);
  search.query = "name";
  await visit(target);
  await visit(target);
  expect(fetch).toHaveBeenCalledTimes(9);
});

test("an error is never kept for retry and an expired lookup cannot evict its replacement", async () => {
  const old = Promise.withResolvers<CatalogPage>();
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockRejectedValueOnce("offline")
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce(result("recent"));
  const search = new CatalogSearch();
  const leave = search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.error).toBe("offline");
  const retry = search.retry();
  leave();
  await vi.advanceTimersByTimeAsync(30_001);
  const leaveAgain = search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  leaveAgain();
  old.reject("late");
  await retry;
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(fetch).toHaveBeenCalledTimes(3);
  expect(search.hits).toEqual(result("recent").hits);
  expect(search.error).toBe("");
});

test("filter tags can be reused without restoring a previous selection", async () => {
  const tags = [{ id: "tech", name: "Technology" }];
  const request = vi.mocked(api.catalogCategories).mockResolvedValue(tags);
  const search = new CatalogSearch();
  const leave = search.loadCategories("mod", target.id);
  await vi.runAllTimersAsync();
  leave();
  search.selected = ["tech"];
  search.loadCategories("mod", target.id);
  await vi.runAllTimersAsync();
  expect(search.selected).toEqual([]);
  expect(search.categories).toEqual(tags);
  expect(request).toHaveBeenCalledOnce();
  search.loadCategories("resourcePack", target.id);
  await vi.runAllTimersAsync();
  expect(request).toHaveBeenCalledTimes(2);
});

test("retrying unavailable filters leaves the current results and sort order in place", async () => {
  const tags = [{ id: "tech", name: "Technology" }];
  const filters = vi
    .mocked(api.catalogCategories)
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce(tags);
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const search = new CatalogSearch();
  search.sort = "updated";
  search.loadCategories("mod", target.id);
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.categoriesFailed).toBe(true);
  expect(search.error).toBe("");
  const hits = search.hits;
  await search.readCategories("mod");
  expect(search.categories).toEqual(tags);
  expect(search.categoriesFailed).toBe(false);
  expect(search.sort).toBe("updated");
  expect(search.hits).toBe(hits);
  expect(filters).toHaveBeenCalledTimes(2);
  expect(fetch).toHaveBeenCalledOnce();
});

test("a late filter error cannot replace the options for a different source", async () => {
  const pending = Promise.withResolvers<never>();
  const tags = [{ id: "1", name: "Current" }];
  vi.mocked(api.catalogCategories).mockReturnValueOnce(pending.promise).mockResolvedValueOnce(tags);
  const search = new CatalogSearch();
  const leave = search.loadCategories("mod", target.id);
  leave();
  search.source = "curseforge";
  search.loadCategories("mod", target.id);
  await vi.runAllTimersAsync();
  pending.reject("offline");
  await vi.runAllTimersAsync();
  expect(search.categories).toEqual(tags);
  expect(search.categoriesFailed).toBe(false);
});

test("the return window starts when the reader leaves a loaded catalog", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValueOnce(result("old"))
    .mockResolvedValueOnce(result("updated"));
  const search = new CatalogSearch();
  const first = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(90_000);
  first();
  const second = search.schedule(target, "mod");
  expect(search.hits).toEqual(result("old").hits);
  expect(search.loading).toBe(false);
  await vi.advanceTimersByTimeAsync(90_000);
  second();
  await vi.advanceTimersByTimeAsync(29_000);
  search.schedule(target, "mod")();
  expect(fetch).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(30_001);
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.hits).toEqual(result("updated").hits);
});

test("frequent visits cannot keep the same results for more than five minutes", async () => {
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const search = new CatalogSearch();
  for (let visit = 0; visit < 15; visit++) {
    const leave = search.schedule(target, "mod");
    await vi.advanceTimersByTimeAsync(10_000);
    leave();
    await vi.advanceTimersByTimeAsync(10_000);
  }
  expect(fetch).toHaveBeenCalledOnce();
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(fetch).toHaveBeenCalledTimes(2);
});

test("only eight recent listings are retained", async () => {
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const search = new CatalogSearch();
  for (const id of ["1", "2", "3", "4", "5", "6", "7", "8", "9", "2", "1"]) {
    const leave = search.schedule({ ...target, id }, "mod");
    await vi.runAllTimersAsync();
    leave();
  }
  expect(fetch).toHaveBeenCalledTimes(10);
  expect(fetch.mock.calls.at(-1)?.[0]).toBe("1");
});

test("returning to the same catalog restores the last search without a typing delay", async () => {
  const previews = new CatalogPreviews();
  vi.mocked(api.catalogCategories).mockResolvedValue([{ id: "tech", name: "Technology" }]);
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("Sodium"));
  const first = new CatalogSearch(previews);
  const closeFilters = first.loadCategories("mod", target.id);
  first.query = "sodium";
  first.sort = "updated";
  first.selected = ["tech"];
  const leave = first.schedule(target, "mod");
  await vi.runAllTimersAsync();
  closeFilters();
  leave();

  const reopened = new CatalogSearch(previews);
  reopened.loadCategories("mod", target.id);
  reopened.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(0);
  expect(reopened.query).toBe("sodium");
  expect(reopened.sort).toBe("updated");
  expect(reopened.selected).toEqual(["tech"]);
  expect(reopened.hits).toEqual(first.hits);
  expect(fetch).toHaveBeenCalledOnce();
});

test("a previous search stays within its instance, content kind and provider", async () => {
  const previews = new CatalogPreviews();
  vi.mocked(api.catalogCategories).mockResolvedValue([]);
  vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const first = new CatalogSearch(previews);
  first.query = "private query";
  first.selected = ["tech"];
  first.sort = "downloads";
  first.schedule(target, "mod")();
  for (const [kind, id, source] of [
    ["mod", "other", "modrinth"],
    ["mod", target.id, "curseforge"],
    ["shaderPack", target.id, "modrinth"],
  ] as const) {
    const next = new CatalogSearch(previews);
    next.source = source;
    next.loadCategories(kind, id);
    expect(next.query).toBe("");
    expect(next.selected).toEqual([]);
    expect(next.sort).toBe("relevance");
  }
  await vi.runAllTimersAsync();
});

test("returning to a scrolled catalog restores its position only for the same search", async () => {
  const previews = new CatalogPreviews();
  vi.mocked(api.catalogCategories).mockResolvedValue([]);
  vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  const first = new CatalogSearch(previews);
  first.query = "sodium";
  first.sort = "updated";
  const leave = first.schedule(target, "mod");
  await vi.runAllTimersAsync();
  first.position.top = 716;
  leave();

  const restored = new CatalogSearch(previews);
  restored.loadCategories("mod", target.id);
  restored.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(restored.position.top).toBe(716);
  restored.sort = "downloads";
  restored.schedule(target, "mod");
  expect(restored.position.top).toBe(0);
  first.position.top = 220;
  expect(restored.position.top).toBe(0);
});

test("a category refresh keeps available filters and drops retired ones", async () => {
  const previews = new CatalogPreviews();
  const categories = vi.mocked(api.catalogCategories);
  categories.mockResolvedValueOnce([
    { id: "removed", name: "Old" },
    { id: "tech", name: "Technology" },
  ]);
  const first = new CatalogSearch(previews);
  await first.readCategories("mod");
  first.selected = ["removed", "tech"];
  first.schedule(target, "mod")();
  await vi.advanceTimersByTimeAsync(30_001);

  const reopened = new CatalogSearch(previews);
  categories.mockRejectedValueOnce(new Error("offline"));
  reopened.loadCategories("mod", target.id);
  await vi.runAllTimersAsync();
  expect(reopened.categoriesFailed).toBe(true);
  expect(reopened.selected).toEqual(["removed", "tech"]);

  categories.mockResolvedValueOnce([{ id: "tech", name: "Technology" }]);
  await reopened.readCategories("mod");
  expect(reopened.categoriesFailed).toBe(false);
  expect(reopened.selected).toEqual(["tech"]);
  const search = vi.mocked(api.searchCatalog).mockResolvedValue(result("one"));
  reopened.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.mock.calls.at(-1)?.[4]).toEqual(["tech"]);
});

test("reopening the instance at the top shows the first page without a loading state", async () => {
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("Sodium", true));
  const leave = new CatalogSearch().schedule(target, "mod");
  await vi.runAllTimersAsync();
  leave();

  const reopened = new CatalogSearch();
  reopened.schedule(target, "mod");
  expect(reopened.loading).toBe(false);
  expect(reopened.hits).toEqual(result("Sodium").hits);
  expect(reopened.hasMore).toBe(true);
  expect(fetch).toHaveBeenCalledOnce();
});

test("reopening a different instance cannot reuse a private search or position", async () => {
  const fetch = vi.mocked(api.searchCatalog).mockResolvedValue(result("Sodium"));
  const first = new CatalogSearch();
  const close = first.schedule(target, "mod");
  await vi.runAllTimersAsync();
  first.position.top = 780;
  close();
  const second = new CatalogSearch();
  second.schedule({ ...target, id: "another" }, "mod");
  expect(second.hits).toEqual([]);
  expect(second.position.top).toBe(0);
  expect(fetch).toHaveBeenCalledTimes(2);
  await vi.runAllTimersAsync();
});

test("a new route can join a pending first page after the old route is gone", async () => {
  const pending = Promise.withResolvers<CatalogPage>();
  const fetch = vi.mocked(api.searchCatalog).mockReturnValue(pending.promise);
  const old = new CatalogSearch();
  old.schedule(target, "mod")();
  const current = new CatalogSearch();
  current.schedule(target, "mod");
  pending.resolve(result("Sodium"));
  await vi.runAllTimersAsync();
  expect(fetch).toHaveBeenCalledOnce();
  expect(current.hits).toEqual(result("Sodium").hits);
  expect(old.hits).toHaveLength(0);
});
