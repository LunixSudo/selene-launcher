import { beforeEach, expect, test, vi } from "vitest";
import { api, type LoaderRelease, type VersionChange, type VersionSummary } from "#lib/api.ts";
import { VersionChoices } from "./version-choices.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: { versions: vi.fn(), loaderVersions: vi.fn(), previewVersionChange: vi.fn() },
}));

const games: VersionSummary[] = [
  { id: "27w01a", kind: "snapshot", releaseTime: "" },
  { id: "26.4.1", kind: "release", releaseTime: "" },
  { id: "1.21.4", kind: "release", releaseTime: "" },
  { id: "b1.7.3", kind: "old_beta", releaseTime: "" },
];
const builds: LoaderRelease[] = ["0.18", "0.17"].map((version) => ({
  version,
  stable: true,
  recommended: false,
}));
const current = {
  id: "tree",
  version: "1.21.4",
  loader: { loader: "fabric" as const, version: "0.17" },
};
const plan: VersionChange = { updated: [], incompatible: ["Previous"], unknown: [] };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.versions).mockResolvedValue(games);
  vi.mocked(api.loaderVersions).mockResolvedValue(builds);
});

test("hiding a selected snapshot or beta returns to a visible release", async () => {
  const versions = new VersionChoices();
  await versions.load();
  expect(versions.game).toBe("26.4.1");
  for (const [kind, version] of [
    ["snapshots", "27w01a"],
    ["old", "b1.7.3"],
  ] as const) {
    versions.filter(kind, true);
    await versions.chooseGame(version);
    expect(versions.target?.version).toBe(version);
    versions.filter(kind, false);
    expect(versions.target?.version).toBe("26.4.1");
    expect(versions.options.some(({ value }) => value === version)).toBe(false);
  }
});

test("retrying a failed version list clears the error and restores selection", async () => {
  vi.mocked(api.versions).mockRejectedValueOnce("offline");
  const versions = new VersionChoices();
  await versions.load();
  expect(versions.error).toBe("offline");
  expect(versions.target).toBeNull();
  await versions.load();
  expect(versions.error).toBe("");
  expect(versions.target).toEqual({ version: "26.4.1", loader: null });
});

test("an existing snapshot is visible even if the manifest no longer lists it", async () => {
  const versions = new VersionChoices({ ...current, version: "24w15a", loader: null });
  await versions.load();
  expect(versions.options.map(({ value }) => value)).toEqual(["24w15a", "26.4.1", "1.21.4"]);
  expect(versions.unchanged).toBe(true);
});

test("a late loader response never pins the wrong build, even after switching back", async () => {
  const versions = new VersionChoices();
  await versions.load();
  const network = Promise.withResolvers<LoaderRelease[]>();
  vi.mocked(api.loaderVersions).mockReturnValueOnce(network.promise);
  const old = versions.chooseLoader("quilt");
  expect(versions.target).toBeNull();
  await versions.chooseLoader(null);
  await versions.chooseLoader("quilt");
  network.resolve([]);
  await old;
  expect(versions.target?.loader).toEqual({ loader: "quilt", version: "0.18" });
  vi.mocked(api.loaderVersions).mockRejectedValueOnce("disconnected");
  await versions.chooseGame("1.21.4");
  expect(versions.target).toBeNull();
  expect(versions.loaderError).toBe("disconnected");
  await versions.loadBuilds();
  expect(versions.loaderError).toBe("");
  expect(versions.target?.loader?.version).toBe("0.18");
});

test("a preview belongs to its exact game and loader, including late replies", async () => {
  const versions = new VersionChoices(current);
  await versions.load();
  expect(versions.target?.loader?.version).toBe("0.17");
  expect(versions.unchanged).toBe(true);
  await versions.chooseGame("26.4.1");
  const first = Promise.withResolvers<VersionChange>();
  vi.mocked(api.previewVersionChange)
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce(plan);
  const pending = versions.check();
  versions.chooseBuild("0.17");
  expect(versions.checking).toBe(false);
  await versions.check();
  first.resolve({ ...plan, incompatible: ["Stale"] });
  await pending;
  expect(versions.preview).toEqual(plan);
  expect(api.previewVersionChange).toHaveBeenLastCalledWith("tree", "26.4.1", current.loader);
  versions.chooseBuild("0.18");
  expect(versions.preview).toBeNull();
  await versions.chooseGame("1.21.4");
  expect(versions.unchanged).toBe(true);
});
