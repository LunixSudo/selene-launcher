import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type CatalogItem, type InstallPreview } from "#lib/api.ts";
import { CatalogQueue } from "./catalog-queue.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: {
    prefetchCatalog: vi.fn(async () => {}),
    releaseCatalogPrefetch: vi.fn(async () => {}),
  },
}));

const item = (id: string): CatalogItem => ({ id, source: "modrinth" });
const tick = () => vi.advanceTimersByTimeAsync(0);

function plan(id: string, queued: boolean, dependency?: string): InstallPreview {
  const ids = dependency ? [id, dependency] : [id];
  return {
    ticket: queued ? null : Number(id) + 10,
    ...(queued ? { prefetch: Number(id) } : {}),
    mods: ids.map((name) => ({
      project: item(name),
      kind: "mod",
      requested: name === id,
      title: name,
      sha1: name.repeat(40),
    })),
    manual: [],
  };
}

function fixture(dependency?: string, server = false) {
  const first = Promise.withResolvers<boolean>();
  const writes: string[] = [];
  const check = vi.fn(async (project: CatalogItem, _kind: string, queued: boolean) =>
    plan(project.id, queued, dependency),
  );
  const failed = vi.fn();
  const queue = new CatalogQueue({
    server,
    writable: () => true,
    eligible: () => true,
    check,
    write: async (project, _kind, ticket) => {
      expect(ticket).toBe(Number(project.id) + 10);
      writes.push(project.id);
      if (project.id === "1") return first.promise;
      return true;
    },
    failed,
  });
  const click = (id: string) => queue.requestInstall(item(id), "mod");
  return { queue, first, writes, click, failed, check };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
});
afterEach(() => vi.useRealTimers());

test("one writer and two approved downloads fill all slots, replacing the first to finish", async () => {
  const { queue, first, writes, click, failed } = fixture();
  const second = Promise.withResolvers<void>();
  const third = Promise.withResolvers<void>();
  const fourth = Promise.withResolvers<void>();
  const prepare = vi
    .mocked(api.prefetchCatalog)
    .mockReturnValueOnce(second.promise)
    .mockReturnValueOnce(third.promise)
    .mockReturnValueOnce(fourth.promise);
  for (const id of ["1", "2", "3", "4"]) void click(id);
  await tick();
  expect(writes).toEqual(["1"]);
  expect(prepare.mock.calls).toEqual([
    [false, 2, []],
    [false, 3, []],
  ]);
  third.resolve();
  await tick();
  expect(prepare).toHaveBeenLastCalledWith(false, 4, []);
  expect(writes).toEqual(["1"]);
  first.resolve(true);
  await tick();
  // We can plan the next install against the files on disk while this download is running.
  expect(writes).toEqual(["1"]);
  second.resolve();
  await tick();
  expect(writes).toEqual(["1", "2", "3"]);
  fourth.resolve();
  await tick();
  expect(writes).toEqual(["1", "2", "3", "4"]);
  expect(queue.active).toBe(false);
  expect(failed).not.toHaveBeenCalled();
  expect(vi.mocked(api.releaseCatalogPrefetch).mock.calls).toEqual([
    [false, 2],
    [false, 3],
    [false, 4],
  ]);
});

test("never start a dependent transfer before approval or a durable save", async () => {
  const { queue, first, writes, click } = fixture("x", true);
  const saved = Promise.withResolvers<void>();
  queue.observe({ changed: vi.fn(), flush: () => saved.promise, failed: vi.fn() });
  void click("1");
  void click("2");
  await tick();
  expect(queue.preview?.mods[1]?.project.id).toBe("x");
  expect(api.prefetchCatalog).not.toHaveBeenCalled();
  void queue.install();
  await tick();
  expect(writes).toEqual([]);
  expect(api.prefetchCatalog).not.toHaveBeenCalled();
  saved.resolve();
  await tick();
  expect(queue.preview).toBeNull();
  expect(queue.status(item("x"))).toBeDefined();
  void click("x");
  expect(queue.size).toBe(2);
  expect(api.prefetchCatalog).toHaveBeenCalledExactlyOnceWith(true, 2, ["x".repeat(40)]);
  first.resolve(true);
  await tick();
  expect(writes).toEqual(["1", "2"]);
});

test("cancelling releases staged bytes and late previews without publishing either", async () => {
  const { queue, first, writes, click, check } = fixture();
  const late = Promise.withResolvers<InstallPreview>();
  const inFlight = Promise.withResolvers<void>();
  vi.mocked(api.prefetchCatalog).mockReturnValueOnce(inFlight.promise);
  void click("1");
  void click("2");
  await tick();
  check.mockReturnValueOnce(late.promise);
  void click("3");
  queue.cancelPending();
  expect(api.releaseCatalogPrefetch).toHaveBeenCalledWith(false, 2);
  inFlight.resolve();
  late.resolve(plan("3", true));
  first.resolve(true);
  await tick();
  expect(api.releaseCatalogPrefetch).toHaveBeenCalledWith(false, 3);
  expect(api.prefetchCatalog).toHaveBeenCalledOnce();
  expect(writes).toEqual(["1"]);
  expect(queue.active).toBe(false);
});

test("lost read-ahead falls back to a checked write and changed dependencies need new consent", async () => {
  const { queue, first, writes, click, check, failed } = fixture();
  vi.mocked(api.prefetchCatalog).mockRejectedValueOnce(new Error("staging unavailable"));
  void click("1");
  void click("2");
  await tick();
  check.mockResolvedValueOnce(plan("2", false, "y"));
  first.resolve(true);
  await tick();
  expect(queue.preview?.mods[1]?.project.id).toBe("y");
  expect(writes).toEqual(["1"]);
  await queue.install();
  expect(writes).toEqual(["1", "2"]);
  expect(failed).not.toHaveBeenCalled();
});
