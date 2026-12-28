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
const legacyGames: VersionSummary[] = [
  ...games,
  { id: "1.13.2", kind: "release", releaseTime: "", availableLoaders: ["forge", "rift", "rift"] },
  {
    id: "1.12.2",
    kind: "release",
    releaseTime: "",
    availableLoaders: ["forge", "legacyfabric", "liteloader"],
  },
  {
    id: "1.7.10",
    kind: "release",
    releaseTime: "",
    availableLoaders: ["forge", "legacyfabric", "ornithe"],
  },
];
const limitedGames: VersionSummary[] = [
  ...games,
  {
    id: "1.14.4",
    kind: "release",
    releaseTime: "",
    availableLoaders: ["fabric", "forge", "quilt", "ornithe", "ornithequilt"],
  },
  {
    id: "1.8.9",
    kind: "release",
    releaseTime: "",
    availableLoaders: ["forge", "legacyfabric", "ornithe", "ornithequilt", "liteloader"],
  },
  { id: "1.7.9", kind: "release", releaseTime: "", availableLoaders: ["ornithe", "ornithequilt"] },
  { id: "1.0", kind: "release", releaseTime: "", availableLoaders: ["ornithe", "modloader"] },
];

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

test("the loader list follows the game and accepts a commit ID as a build", async () => {
  vi.mocked(api.versions).mockResolvedValue(legacyGames);
  vi.mocked(api.loaderVersions).mockResolvedValue([
    { version: "d4cd7b0", recommended: true, stable: true },
  ]);
  const choices = new VersionChoices();
  await choices.load();
  expect(choices.loaders).toEqual(["fabric", "neoforge", "forge", "quilt"]);
  await choices.chooseGame("1.13.2");
  expect(choices.loaders).toEqual(["forge", "rift"]);
  await choices.chooseLoader("rift");
  expect(choices.target?.loader).toEqual({ loader: "rift", version: "d4cd7b0" });
  await choices.chooseGame("1.12.2");
  expect(choices.loaders).toEqual(["forge", "legacyfabric", "liteloader"]);
  expect(choices.loader).toBe("rift");
  expect(choices.builds).toEqual([]);
  expect(choices.target).toBeNull();
  expect(api.loaderVersions).toHaveBeenCalledTimes(1);
  await choices.chooseLoader(null);
  expect(choices.target).toEqual({ version: "1.12.2", loader: null });
});

test("the picker preserves the manifest order even when only two loaders work", async () => {
  vi.mocked(api.versions).mockResolvedValue(limitedGames);
  const choices = new VersionChoices();
  await choices.load();
  expect(choices.hasLegacyLoaders).toBe(false);
  for (const game of limitedGames) {
    if (!game.availableLoaders) continue;
    await choices.chooseGame(game.id);
    expect(choices.loaders).toEqual(game.availableLoaders);
    expect(choices.hasLegacyLoaders).toBe(true);
    expect(choices.target).toEqual({ version: game.id, loader: null });
  }
});

test("an empty loader list allows vanilla only", async () => {
  vi.mocked(api.versions).mockResolvedValue([
    { id: "vanilla", kind: "release", releaseTime: "", availableLoaders: [] },
  ]);
  const choices = new VersionChoices();
  await choices.load();
  expect(choices.loaders).toEqual([]);
  await choices.chooseLoader("forge");
  expect(api.loaderVersions).not.toHaveBeenCalled();
  expect(choices.target).toEqual({ version: "vanilla", loader: null });
});

test("switching to 1.8.9 never replaces Fabric with Legacy Fabric or vanilla", async () => {
  vi.mocked(api.versions).mockResolvedValue(limitedGames);
  const choices = new VersionChoices();
  await choices.load();
  await choices.chooseLoader("fabric");
  await choices.chooseGame("1.8.9");
  choices.chooseBuild("0.18");
  expect(choices.loader).toBe("fabric");
  expect(choices.target).toBeNull();
  expect(api.loaderVersions).toHaveBeenCalledOnce();
  await choices.chooseLoader("legacyfabric");
  expect(choices.target?.loader?.loader).toBe("legacyfabric");
});

test("an existing Fabric instance skips unsupported games but keeps its current version", async () => {
  vi.mocked(api.versions).mockResolvedValue(limitedGames);
  const choices = new VersionChoices({ ...current, version: "1.8.9" });
  await choices.load();
  expect(choices.options.map(({ value }) => value)).toEqual([
    "1.8.9",
    "26.4.1",
    "1.21.4",
    "1.14.4",
  ]);
  expect(choices.target).toBeNull();
  expect(api.loaderVersions).not.toHaveBeenCalled();
  await choices.chooseGame("1.14.4");
  expect(choices.target?.loader?.loader).toBe("fabric");
});

test("leaving a supported game invalidates the pending loader request", async () => {
  vi.mocked(api.versions).mockResolvedValue(legacyGames);
  const pending = Promise.withResolvers<LoaderRelease[]>();
  vi.mocked(api.loaderVersions).mockReturnValueOnce(pending.promise);
  const choices = new VersionChoices();
  await choices.load();
  await choices.chooseGame("1.12.2");
  const old = choices.chooseLoader("liteloader");
  await choices.chooseGame("26.4.1");
  pending.resolve(builds);
  await old;
  expect(choices.target).toBeNull();
  expect(choices.build).toBe("");
  expect(choices.loader).toBe("liteloader");
  await choices.chooseLoader("fabric");
  expect(choices.target?.loader).toEqual({ loader: "fabric", version: "0.18" });
});

test("changing an existing game keeps the loader and offers only compatible versions", async () => {
  vi.mocked(api.versions).mockResolvedValue(legacyGames);
  const choices = new VersionChoices({
    ...current,
    version: "1.7.10",
    loader: { loader: "legacyfabric", version: "0.17" },
  });
  await choices.load();
  expect(choices.options.map(({ value }) => value)).toEqual(["1.12.2", "1.7.10"]);
  expect(choices.unchanged).toBe(true);
  await choices.chooseLoader("fabric");
  await choices.chooseGame("1.12.2");
  expect(choices.target?.loader).toEqual({ loader: "legacyfabric", version: "0.18" });
  await choices.chooseGame("1.7.10");
  expect(choices.unchanged).toBe(true);
});

test("an unlisted game stays visible without a silent loader replacement", async () => {
  vi.mocked(api.versions).mockResolvedValue(legacyGames);
  const choices = new VersionChoices({
    ...current,
    version: "1.6.4",
    loader: { loader: "ornithe", version: "0.17" },
  });
  await choices.load();
  expect(choices.options.map(({ value }) => value)).toEqual(["1.6.4", "1.7.10"]);
  expect(choices.target).toBeNull();
  expect(api.loaderVersions).not.toHaveBeenCalled();
  await choices.chooseGame("1.7.10");
  expect(choices.target?.loader?.loader).toBe("ornithe");
});

test("replacing an unlisted loader build needs an explicit choice", async () => {
  vi.mocked(api.versions).mockResolvedValue(legacyGames);
  vi.mocked(api.loaderVersions).mockResolvedValue([
    { version: "d4cd7b0", recommended: true, stable: true },
  ]);
  const choices = new VersionChoices({
    ...current,
    version: "1.13.2",
    loader: { loader: "rift", version: "1.0" },
  });
  await choices.load();
  choices.chooseBuild("1.0");
  await choices.check();
  expect(api.previewVersionChange).not.toHaveBeenCalled();
  expect(choices.target).toBeNull();
  choices.chooseBuild("d4cd7b0");
  expect(choices.target?.loader).toEqual({ loader: "rift", version: "d4cd7b0" });
});

test("a legacy instance can switch between supported betas without exposing other games", async () => {
  vi.mocked(api.versions).mockResolvedValue([
    { id: "1.21.4", kind: "release", releaseTime: "" },
    { id: "b1.7.3", kind: "old_beta", releaseTime: "", availableLoaders: ["modloader"] },
    { id: "b1.7.2", kind: "old_beta", releaseTime: "", availableLoaders: ["modloader"] },
    { id: "b1.6", kind: "old_beta", releaseTime: "" },
  ]);
  const choices = new VersionChoices({
    ...current,
    version: "b1.7.2",
    loader: { loader: "modloader", version: "0.17" },
  });
  await choices.load();
  expect(choices.options.map(({ value }) => value)).toEqual(["b1.7.3", "b1.7.2"]);
  await choices.chooseGame("b1.7.3");
  expect(choices.target?.loader?.loader).toBe("modloader");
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
