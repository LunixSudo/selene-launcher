import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogHit, type CatalogPage, type PackVersion } from "#lib/api.ts";
import { clearCatalogCache } from "./catalog-cache.ts";
import { catalogs } from "./catalogs.svelte.ts";
import { Modpacks, ModpackVersions } from "./modpacks.svelte.ts";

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
  catalogs.curseforge = true;
  vi.resetAllMocks();
  vi.useFakeTimers();
});
afterEach(() => {
  clearCatalogCache();
  catalogs.curseforge = false;
  vi.useRealTimers();
});

test("history restores the modpack filters and position without a typing delay", async () => {
  search.mockResolvedValue({ hits: [hit("one")], hasMore: false });
  const first = new Modpacks();
  first.query = "Tide";
  first.source = "curseforge";
  first.gameVersion = "1.21.4";
  first.sort = "updated";
  const leave = first.schedule();
  await vi.runAllTimersAsync();
  first.position.top = 813;
  leave();

  const next = new Modpacks();
  next.restore(first.capture());
  next.schedule();
  expect(search).toHaveBeenLastCalledWith("curseforge", "Tide", "1.21.4", "updated", 0);
  expect(search).toHaveBeenCalledOnce();
  expect(next.hits).toEqual(first.hits);
  expect(next.position.top).toBe(813);
  next.gameVersion = "";
  next.schedule();
  expect(next.position.top).toBe(0);
  expect(search).toHaveBeenLastCalledWith("curseforge", "Tide", null, "updated", 0);
});

test("a missing provider cannot redirect a saved modpack query", async () => {
  const next = new Modpacks();
  catalogs.curseforge = false;
  next.restore({
    source: "curseforge",
    query: "Tide",
    sort: "updated",
    gameVersion: "1.21.4",
    top: 530,
  });
  search.mockResolvedValue({ hits: [], hasMore: false });
  next.schedule();
  await vi.runAllTimersAsync();
  expect(next.source).toBe("modrinth");
  expect(next.query).toBe("");
  expect(next.position.top).toBe(0);
  expect(search).toHaveBeenCalledOnce();
  expect(search.mock.calls[0]?.slice(0, 2)).toEqual(["modrinth", ""]);
});

test("back restores loaded pages and continues where the catalog left off", async () => {
  search
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("two")], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("two"), hit("three")], hasMore: false });
  const first = new Modpacks();
  const close = first.schedule();
  await vi.runAllTimersAsync();
  await first.more();
  first.position.top = 2420;
  const saved = first.capture();
  close();

  const next = new Modpacks();
  next.restore(saved);
  next.schedule();
  expect(next.hits).toEqual([hit("one"), hit("two")]);
  expect(next.position.top).toBe(2420);
  await next.more();
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1, 2]);
  expect(next.hits).toEqual([hit("one"), hit("two"), hit("three")]);
});

test("a return after the preview expires reads the current catalog", async () => {
  const previous = new Modpacks();
  search
    .mockResolvedValueOnce({ hits: [hit("old")], hasMore: false })
    .mockResolvedValueOnce({ hits: [hit("fresh")], hasMore: false });
  const close = previous.schedule();
  await vi.runAllTimersAsync();
  previous.position.top = 454;
  const saved = previous.capture();
  close();
  await vi.advanceTimersByTimeAsync(30_001);
  const next = new Modpacks();
  next.restore(saved);
  next.schedule();
  await vi.runAllTimersAsync();
  expect(next.hits).toEqual([hit("fresh")]);
});

test("the modpack catalog starts immediately and only delays a changed search term", async () => {
  search.mockResolvedValue({ hits: [hit("one")], hasMore: false });
  const packs = new Modpacks();
  const first = packs.schedule();
  expect(search).toHaveBeenCalledOnce();
  first();
  packs.query = "sky";
  const typed = packs.schedule();
  await vi.advanceTimersByTimeAsync(299);
  expect(search).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(1);
  expect(search).toHaveBeenCalledTimes(2);
  typed();
  packs.gameVersion = "1.21.4";
  packs.schedule();
  expect(search).toHaveBeenCalledTimes(3);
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

test("repeated retries share a single pending version check per provider and project", async () => {
  const packs = new Modpacks();
  const slow = Promise.withResolvers<never>();
  const versions = vi
    .mocked(api.modpackVersions)
    .mockRejectedValueOnce("offline")
    .mockReturnValueOnce(slow.promise)
    .mockResolvedValue([]);
  await packs.check(hit("one"));
  const first = packs.check(hit("one"), true);
  const second = packs.check(hit("one"), true);
  await packs.check({ ...hit("one"), source: "curseforge" });
  slow.reject("timeout");
  await Promise.all([first, second]);
  expect(versions).toHaveBeenCalledTimes(3);
  expect(packs.checkErrors["modrinth:one"]).toBe("timeout");
  expect(packs.latest["curseforge:one"]).toBeNull();
  await packs.check(hit("one"), true);
  expect(packs.checkErrors["modrinth:one"]).toBeUndefined();
});

const release: PackVersion = {
  id: "latest",
  name: "Latest",
  gameVersions: ["1.21.4"],
  loaders: ["fabric"],
  published: null,
  release: true,
};

test("switching packs never permits the previous version while offline or loading", async () => {
  const pending = Promise.withResolvers<PackVersion[]>();
  const load = vi
    .mocked(api.modpackVersions)
    .mockResolvedValueOnce([release])
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValueOnce([])
    .mockResolvedValueOnce([{ ...release, id: "new" }]);
  const old = new ModpackVersions("modrinth", "old", "");
  await old.load();
  expect(old.selected?.id).toBe("latest");
  const current = new ModpackVersions("curseforge", "new", "");
  const request = current.load();
  await current.load();
  expect(load).toHaveBeenCalledTimes(2);
  current.value = old.value;
  expect(current.selected).toBeUndefined();
  pending.reject("offline");
  await request;
  expect(current.error).toBe("offline");
  expect(current.selected).toBeUndefined();
  await current.load();
  expect(current.items).toEqual([]);
  expect(current.selected).toBeUndefined();
  await current.load();
  expect(current.selected?.id).toBe("new");
  current.value = "latest";
  expect(current.selected).toBeUndefined();
});

test("a fresh install prefers matching game versions and an update prefers a release", async () => {
  const beta = { ...release, id: "beta", gameVersions: ["1.20.1"], release: false };
  vi.mocked(api.modpackVersions).mockResolvedValue([beta, release]);
  const install = new ModpackVersions("modrinth", "one", "1.20.1");
  const update = new ModpackVersions("modrinth", "one", "");
  await Promise.all([install.load(), update.load()]);
  expect(install.selected?.id).toBe("beta");
  expect(update.selected?.id).toBe("latest");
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

test("reopening a modpack listing at the top reuses an empty response", async () => {
  search.mockResolvedValue({ hits: [], hasMore: false });
  const first = new Modpacks();
  first.query = "empty";
  const leave = first.schedule();
  await vi.runAllTimersAsync();
  leave();
  const next = new Modpacks();
  next.restore(first.capture());
  next.schedule();
  expect(next.loading).toBe(false);
  expect(next.hits).toHaveLength(0);
  expect(search).toHaveBeenCalledOnce();
});

test.each([0, 690])("a pending next page survives a round trip at scrollTop %i", async (top) => {
  const page = Promise.withResolvers<CatalogPage>();
  search
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockReturnValueOnce(page.promise);
  const old = new Modpacks();
  const close = old.schedule();
  await vi.runAllTimersAsync();
  old.position.top = top;
  const pending = old.more();
  const view = old.capture();
  close();
  page.resolve({ hits: [hit("two")], hasMore: false });
  await pending;

  const next = new Modpacks();
  next.restore(view);
  next.schedule();
  await next.more();
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1]);
  expect(old.hits).toEqual([hit("one")]);
  expect(next.hits).toEqual([hit("one"), hit("two")]);
});

test.each([0, 690])("a failed page can be retried after leaving at scrollTop %i", async (top) => {
  const page = Promise.withResolvers<CatalogPage>();
  search
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockReturnValueOnce(page.promise)
    .mockResolvedValueOnce({ hits: [hit("two")], hasMore: false });
  const old = new Modpacks();
  const close = old.schedule();
  await vi.runAllTimersAsync();
  old.position.top = top;
  const pending = old.more();
  const view = old.capture();
  close();
  page.reject(new Error("offline"));
  await pending;

  const next = new Modpacks();
  next.restore(view);
  next.schedule();
  await next.more();
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1, 1]);
  expect(next.error).toBe("");
  expect(next.hits).toEqual([hit("one"), hit("two")]);
});

test("a gap before the first result is skipped on return too", async () => {
  search
    .mockResolvedValueOnce({ hits: [], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("one")], hasMore: true })
    .mockResolvedValueOnce({ hits: [hit("two")], hasMore: false });
  const first = new Modpacks();
  const close = first.schedule();
  await vi.runAllTimersAsync();
  close();
  const next = new Modpacks();
  next.schedule();
  expect(next.loading).toBe(false);
  expect(next.hits).toEqual([hit("one")]);
  await next.more();
  expect(next.hits).toEqual([hit("one"), hit("two")]);
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1, 2]);
});

test("an empty first page can be left while the second page is loading", async () => {
  const page = Promise.withResolvers<CatalogPage>();
  search.mockResolvedValueOnce({ hits: [], hasMore: true }).mockReturnValueOnce(page.promise);
  const old = new Modpacks();
  const close = old.schedule();
  await vi.runAllTimersAsync();
  close();

  const next = new Modpacks();
  next.schedule();
  await vi.runAllTimersAsync();
  page.resolve({ hits: [hit("one")], hasMore: false });
  await vi.runAllTimersAsync();
  expect(search.mock.calls.map((call) => call[4])).toEqual([0, 1]);
  expect(old.hits).toHaveLength(0);
  expect(next.hits).toEqual([hit("one")]);
});
