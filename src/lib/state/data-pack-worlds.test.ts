import { beforeEach, expect, test, vi } from "vitest";
import { api, type World } from "#lib/api.ts";
import { DataPackWorlds, worldOptions } from "./data-pack-worlds.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({ api: { worlds: vi.fn() } }));

const world = (folder: string): World => ({
  folder,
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
  const picker = new DataPackWorlds("demo");
  await picker.load();
  expect(picker.options?.map((option) => option.label)).toEqual(["Farm (one)", "Farm (two)"]);
  expect(worldOptions([world("one")], "Farm")[0].label).toBe("Farm (one)");
  expect(picker.folder).toBe("one");
  picker.select("two");
  picker.select("missing");
  expect(picker.folder).toBe("two");
});

test("numbered save folders distinguish copies without repeating the world name", () => {
  const saves = [world("Farm"), world("Farm (2)"), world("backup")];
  expect(worldOptions(saves)).toEqual([
    { value: "Farm", label: "Farm" },
    { value: "Farm (2)", label: "Farm (2)" },
    { value: "backup", label: "Farm (backup)" },
  ]);
  expect(worldOptions(saves, "Farm")[0].label).not.toBe("Farm");
  expect(worldOptions(saves, "Farm (2)")[1].label).not.toBe("Farm (2)");
  const other = { ...world("new"), name: "Farm (2)" };
  const names = worldOptions([...saves, other]).map((option) => option.label);
  expect(new Set(names).size).toBe(names.length);
  const numeric = worldOptions([...saves, world("2")]);
  expect(numeric[1].label).not.toBe(numeric[3].label);
  expect(worldOptions([world("Farm (2)")])[0].label).toBe("Farm");
});

test("a failed refresh clears the destination and a retry preserves a valid choice", async () => {
  const picker = new DataPackWorlds("a");
  await picker.load();
  picker.select("two");
  vi.mocked(api.worlds).mockRejectedValueOnce("locked");
  const pending = picker.load();
  expect(picker.folder).toBeNull();
  await pending;
  expect(picker.error).toBe("locked");
  expect(picker.options).toBeNull();
  await picker.load();
  expect(picker.error).toBe("");
  expect(picker.folder).toBe("two");
});

test("a missing world never redirects an installation to the next save", async () => {
  const picker = new DataPackWorlds("a");
  await picker.load();
  vi.mocked(api.worlds)
    .mockResolvedValueOnce([world("two")])
    .mockResolvedValueOnce([]);
  await picker.load();
  expect(picker.folder).toBeNull();
  picker.select("two");
  expect(picker.folder).toBe("two");
  await picker.load();
  expect(picker.folder).toBeNull();
  expect(picker.options).toEqual([]);
  expect(picker.error).toBe("");
});

test("a late response after leaving the picker cannot restore a previous destination", async () => {
  const slow = Promise.withResolvers<World[]>();
  vi.mocked(api.worlds).mockReturnValueOnce(slow.promise);
  const picker = new DataPackWorlds("a");
  const stop = picker.connect();
  stop();
  await picker.load();
  slow.resolve([world("old")]);
  await slow.promise;
  expect(picker.folder).toBe("one");
  expect(new DataPackWorlds("b").folder).toBeNull();
});
