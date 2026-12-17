import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogHit, type CatalogPage } from "#lib/api.ts";
import { Modpacks } from "./modpacks.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: { searchModpacks: vi.fn(), versions: vi.fn(), modpackVersions: vi.fn() },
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

const search = vi.mocked(api.searchModpacks);

beforeEach(() => {
  vi.resetAllMocks();
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

test("changing filters discards every previous install action even when the new request fails", async () => {
  search
    .mockResolvedValueOnce({ hits: [hit("old")], hasMore: true })
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ hits: [hit("new")], hasMore: false });
  const packs = new Modpacks();
  const cancel = packs.schedule();
  await vi.runAllTimersAsync();
  expect(packs.hits).toHaveLength(1);
  cancel();
  packs.source = "curseforge";
  packs.gameVersion = "1.21.4";
  packs.schedule();
  expect(packs.hits).toEqual([]);
  expect(packs.hasMore).toBe(false);
  await vi.runAllTimersAsync();
  expect(packs.hits).toEqual([]);
  expect(packs.error).toBe("offline");
  await Promise.all([packs.retry(), packs.retry()]);
  expect(search).toHaveBeenCalledTimes(3);
  expect(search).toHaveBeenLastCalledWith("curseforge", "", "1.21.4", "downloads", 0);
  expect(packs.hits).toEqual([hit("new")]);
  expect(packs.error).toBe("");
});

test("a late error cannot interfere with the next typing delay", async () => {
  const old = Promise.withResolvers<CatalogPage>();
  search
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce({ hits: [hit("new")], hasMore: false });
  const packs = new Modpacks();
  const cancel = packs.schedule();
  await vi.runAllTimersAsync();
  cancel();
  packs.query = "new";
  packs.schedule();
  old.reject("offline");
  await old.promise.catch(() => {});
  expect(packs.loading).toBe(true);
  expect(packs.error).toBe("");
  await vi.runAllTimersAsync();
  expect(packs.hits).toEqual([hit("new")]);
});

test("retry keeps previous pages and skips duplicates in the same response", async () => {
  const packs = new Modpacks();
  search
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ hits: [hit("one"), hit("two"), hit("two")], hasMore: false });
  packs.schedule();
  await vi.runAllTimersAsync();
  await packs.more();
  await packs.more();
  expect(search).toHaveBeenCalledTimes(2);
  expect(packs.hits).toEqual([hit("one")]);
  await packs.retry();
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1, 1]);
  expect(packs.hits).toEqual([hit("one"), hit("two")]);
});

test("failed version lookups can be retried without repeating the search", async () => {
  const packs = new Modpacks();
  vi.mocked(api.versions).mockRejectedValueOnce("offline").mockResolvedValueOnce([]);
  vi.mocked(api.modpackVersions).mockRejectedValueOnce("offline").mockResolvedValueOnce([]);
  await packs.loadReleases();
  expect(packs.releasesError).toBe("offline");
  await packs.loadReleases();
  expect(packs.releasesError).toBe("");
  await packs.check(hit("one"));
  expect(packs.checkErrors["modrinth:one"]).toBe("offline");
  await packs.check(hit("one"), true);
  expect(packs.checkErrors["modrinth:one"]).toBeUndefined();
  expect(packs.latest["modrinth:one"]).toBeNull();
  expect(search).not.toHaveBeenCalled();
});
