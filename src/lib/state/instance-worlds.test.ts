import { beforeEach, expect, test, vi } from "vitest";
import { api, type World } from "#lib/api.ts";
import { InstanceWorlds, worldOptions } from "./instance-worlds.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({ api: { worlds: vi.fn() } }));

const world = (folder: string): World => ({
  folder,
  revision: "a1",
  name: "Farm",
  icon: null,
  gameMode: null,
  lastPlayed: null,
});

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.worlds).mockResolvedValue([world("one"), world("two")]);
});

test("identical names show the folder and only a listed folder can be selected", async () => {
  const picker = new InstanceWorlds("demo");
  await picker.load();
  expect(picker.options?.map((option) => option.label)).toEqual(["Farm (one)", "Farm (two)"]);
  expect(worldOptions([world("one")], "Farm")[0]?.label).toBe("Farm (one)");
  expect(picker.dataPackFolder).toBe("one");
  picker.selectDataPack("two");
  picker.selectDataPack("missing");
  expect(picker.dataPackFolder).toBe("two");
});

test("numbered save folders distinguish copies without repeating the world name", () => {
  const saves = [world("Farm"), world("Farm (2)"), world("backup")];
  expect(worldOptions(saves)).toEqual([
    { value: "Farm", label: "Farm" },
    { value: "Farm (2)", label: "Farm (2)" },
    { value: "backup", label: "Farm (backup)" },
  ]);
  expect(worldOptions(saves, "Farm")[0]?.label).toBe("Farm (Farm)");
  expect(worldOptions(saves, "Farm (2)")[1]?.label).toBe("Farm (Farm (2))");
  const other = { ...world("new"), name: "Farm (2)" };
  const names = worldOptions([...saves, other]).map((option) => option.label);
  expect(new Set(names).size).toBe(names.length);
  const numeric = worldOptions([...saves, world("2")]);
  expect(numeric.map((option) => option.label)).toEqual([
    "Farm",
    "Farm (Farm (2))",
    "Farm (backup)",
    "Farm (2)",
  ]);
  expect(worldOptions([world("Farm (2)")])[0]?.label).toBe("Farm");
});

test("a failed refresh clears the destination and a retry preserves a valid choice", async () => {
  const picker = new InstanceWorlds("a");
  await picker.load();
  picker.selectDataPack("two");
  vi.mocked(api.worlds).mockRejectedValueOnce("locked");
  const pending = picker.load();
  expect(picker.dataPackFolder).toBeNull();
  await pending;
  expect(picker.error).toBe("locked");
  expect(picker.options).toBeNull();
  await picker.load();
  expect(picker.error).toBe("");
  expect(picker.dataPackFolder).toBe("two");
});

test("a missing world never redirects an installation to the next save", async () => {
  const picker = new InstanceWorlds("a");
  await picker.load();
  vi.mocked(api.worlds)
    .mockResolvedValueOnce([world("two")])
    .mockResolvedValueOnce([]);
  await picker.load();
  expect(picker.dataPackFolder).toBeNull();
  picker.selectDataPack("two");
  expect(picker.dataPackFolder).toBe("two");
  await picker.load();
  expect(picker.dataPackFolder).toBeNull();
  expect(picker.options).toEqual([]);
  expect(picker.error).toBe("");
});

test("a late response after leaving the picker cannot restore a previous destination", async () => {
  const slow = Promise.withResolvers<World[]>();
  vi.mocked(api.worlds).mockReturnValueOnce(slow.promise);
  const picker = new InstanceWorlds("a");
  const stop = picker.connect();
  stop();
  await picker.load();
  slow.resolve([world("old")]);
  await slow.promise;
  expect(picker.dataPackFolder).toBe("one");
  expect(new InstanceWorlds("b").dataPackFolder).toBeNull();
});

test("Quick Play and the world list share a read until the last view disconnects", async () => {
  const worlds = new InstanceWorlds("demo");
  const pending = Promise.withResolvers<World[]>();
  vi.mocked(api.worlds).mockReturnValueOnce(pending.promise);
  const closeHeader = worlds.connect();
  const closeList = worlds.connect();
  expect(api.worlds).toHaveBeenCalledOnce();
  closeList();
  pending.resolve([world("Home")]);
  await pending.promise;
  expect(worlds.entries?.[0]?.folder).toBe("Home");
  closeHeader();
  expect(worlds.entries).toBeNull();
});

test("Quick Play and data packs follow separate selections through a rename and a removal", async () => {
  const worlds = new InstanceWorlds("demo");
  await worlds.load();
  worlds.playFolder = "one";
  worlds.selectDataPack("two");
  vi.mocked(api.worlds).mockResolvedValueOnce([world("two"), world("Farm (2)")]);
  worlds.followRename("one", "Farm (2)");
  await worlds.load();
  expect(worlds.playFolder).toBe("Farm (2)");
  expect(worlds.dataPackFolder).toBe("two");

  vi.mocked(api.worlds).mockResolvedValueOnce([world("two")]);
  await worlds.load();
  expect(worlds.playFolder).toBe("");
  expect(worlds.dataPackFolder).toBe("two");
  worlds.playFolder = "missing";
  expect(worlds.playFolder).toBe("");
});

test("the data pack picker refreshes once after the game changes its saves", async () => {
  const worlds = new InstanceWorlds("demo");
  const disconnect = worlds.connect();
  await Promise.resolve();
  worlds.selectDataPack("two");
  worlds.watchGame(true);
  vi.mocked(api.worlds).mockResolvedValueOnce([world("new")]);
  worlds.watchGame(false);
  worlds.watchGame(false);
  await Promise.resolve();
  expect(api.worlds).toHaveBeenCalledTimes(2);
  expect(worlds.entries?.[0]?.folder).toBe("new");
  expect(worlds.dataPackFolder).toBeNull();
  disconnect();
});

test("an older read cannot bring back a removed Quick Play target", async () => {
  const worlds = new InstanceWorlds("demo");
  await worlds.load();
  worlds.playFolder = "two";
  const old = Promise.withResolvers<World[]>();
  vi.mocked(api.worlds)
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce([world("one")]);
  const pending = worlds.load();
  await worlds.load();
  old.resolve([world("two")]);
  await pending;
  expect(worlds.playFolder).toBe("");
  expect(worlds.entries?.[0]?.folder).toBe("one");
});
