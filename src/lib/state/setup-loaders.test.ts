import { beforeEach, expect, test, vi } from "vitest";
import { api, type LoaderRelease } from "#lib/api.ts";
import { SetupLoaders } from "./setup-loaders.svelte.ts";

vi.mock("#lib/api.ts", () => ({ api: { loaderVersions: vi.fn() } }));
vi.mock("#lib/errors.ts", () => ({ describeError: () => "offline" }));

const list = (version: string) => [{ version, recommended: false, stable: true }];
const versions = vi.mocked(api.loaderVersions);

beforeEach(() => {
  versions.mockReset().mockResolvedValue([]);
});

test("a slow service does not block the recommended loader", async () => {
  const slow = Promise.withResolvers<LoaderRelease[]>();
  versions.mockImplementation(async (name) => {
    if (name === "quilt") return slow.promise;
    return name === "fabric" ? list("fast") : [];
  });
  const loaders = new SetupLoaders();
  loaders.load("1.21.4");
  await Promise.resolve();
  expect(loaders.pending("quilt")).toBe(true);
  expect(loaders.target).toEqual({ loader: "fabric", version: "fast" });
  loaders.load("1.21.4");
  expect(versions.mock.calls.map(([loader]) => loader)).toEqual([
    "fabric",
    "neoforge",
    "forge",
    "quilt",
  ]);
  slow.resolve(list("late"));
  await vi.waitFor(() => expect(loaders.loading).toBe(false));
  expect(loaders.target?.loader).toBe("fabric");
});

test("a late recommendation cannot change a choice already made", async () => {
  const slow = Promise.withResolvers<LoaderRelease[]>();
  versions.mockImplementation((name) =>
    name === "fabric" ? slow.promise : Promise.resolve(list("ready")),
  );
  const loaders = new SetupLoaders();
  loaders.load("1.21.4");
  await Promise.resolve();
  expect(loaders.target).toBeNull();
  loaders.choose("forge");
  slow.resolve(list("later"));
  await slow.promise;
  expect(loaders.target).toEqual({ loader: "forge", version: "ready" });
});

test("setup checks only supported standard loaders and never waits for a missing one", async () => {
  versions.mockResolvedValue(list("recommended"));
  const loaders = new SetupLoaders();
  loaders.load("1.8.9", ["forge", "legacyfabric", "ornithe", "ornithequilt", "liteloader"]);
  await Promise.resolve();
  expect(versions).toHaveBeenCalledOnce();
  expect(versions).toHaveBeenCalledWith("forge", "1.8.9");
  expect(loaders.options).toEqual(["forge"]);
  expect(loaders.pending("fabric")).toBe(false);
  expect(loaders.loading).toBe(false);
  expect(loaders.target?.loader).toBe("forge");
  loaders.load("1.0", ["ornithe", "modloader"]);
  expect(loaders.options).toEqual([]);
  expect(loaders.loading).toBe(false);
  expect(loaders.target).toBeNull();
  expect(versions).toHaveBeenCalledOnce();
  loaders.load("1.21.4");
  await Promise.resolve();
  expect(loaders.target?.loader).toBe("fabric");
});

test("an updated list for the same game invalidates earlier requests", async () => {
  const slow = Promise.withResolvers<LoaderRelease[]>();
  versions.mockReturnValue(slow.promise);
  const loaders = new SetupLoaders();
  loaders.load("1.8.9");
  versions.mockResolvedValue(list("current"));
  loaders.load("1.8.9", ["forge", "liteloader"]);
  slow.resolve(list("old"));
  await slow.promise;
  expect(loaders.target).toEqual({ loader: "forge", version: "current" });
  expect(loaders.available("fabric")).toBe(false);
  expect(loaders.loading).toBe(false);
});

test("changing versions drops stale results, even after switching back", async () => {
  const slow = Promise.withResolvers<LoaderRelease[]>();
  versions.mockReturnValue(slow.promise);
  const loaders = new SetupLoaders();
  loaders.load("1.21.4");
  loaders.load("1.12.2");
  versions.mockResolvedValue(list("current"));
  loaders.load("1.21.4");
  slow.resolve(list("old"));
  await slow.promise;
  expect(loaders.target).toEqual({ loader: "fabric", version: "current" });
});

test("unavailable builds and failed lookups are distinct and only failures are retried", async () => {
  const loaders = new SetupLoaders();
  versions.mockRejectedValueOnce(new Error());
  loaders.load("1.21.4");
  await Promise.resolve();
  expect(loaders.error).toBe("offline");
  expect(loaders.failed).toEqual(["fabric"]);
  expect(loaders.target).toBeNull();
  versions.mockResolvedValue(list("new"));
  loaders.retry();
  loaders.retry();
  expect(loaders.error).toBeFalsy();
  await Promise.resolve();
  expect(versions).toHaveBeenCalledTimes(5);
  expect(loaders.target).toEqual({ loader: "fabric", version: "new" });
});
