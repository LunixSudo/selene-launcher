import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogPage, type Instance } from "#lib/api.ts";
import { CatalogPreviews, CatalogSearch } from "./catalog-search.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: { searchCatalog: vi.fn(), catalogCategories: vi.fn() },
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
  vi.useFakeTimers();
  vi.stubGlobal("localStorage", { setItem: vi.fn() });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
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
  const leave = search.loadCategories("mod");
  await vi.runAllTimersAsync();
  leave();
  search.selected = ["tech"];
  search.loadCategories("mod");
  await vi.runAllTimersAsync();
  expect(search.selected).toEqual([]);
  expect(search.categories).toEqual(tags);
  expect(request).toHaveBeenCalledOnce();
  search.loadCategories("resourcePack");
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
  search.loadCategories("mod");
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
  const leave = search.loadCategories("mod");
  leave();
  search.source = "curseforge";
  search.loadCategories("mod");
  await vi.runAllTimersAsync();
  pending.reject("offline");
  await vi.runAllTimersAsync();
  expect(search.categories).toEqual(tags);
  expect(search.categoriesFailed).toBe(false);
});

test("the first page expires even if it is opened several times", async () => {
  const fetch = vi
    .mocked(api.searchCatalog)
    .mockResolvedValueOnce(result("old"))
    .mockResolvedValueOnce(result("updated"));
  const search = new CatalogSearch();
  const first = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(29_000);
  first();
  const second = search.schedule(target, "mod");
  await vi.advanceTimersByTimeAsync(1_000);
  expect(fetch).toHaveBeenCalledOnce();
  second();
  search.schedule(target, "mod");
  await vi.runAllTimersAsync();
  expect(search.hits).toEqual(result("updated").hits);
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
