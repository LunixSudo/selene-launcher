import { beforeEach, expect, test, vi } from "vitest";
import type { Instance } from "#lib/api.ts";
import { InstanceList } from "./instance-list.svelte.ts";
import { library } from "./instances.svelte.ts";
import { settings } from "./settings.svelte.ts";

vi.mock("./instances.svelte.ts", () => ({ library: { instances: [] } }));
vi.mock("./settings.svelte.ts", () => ({ settings: {} }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));

function pack(name: string, group: string | null, days: number) {
  return {
    id: name,
    name,
    group,
    version: "1.21.4",
    createdAt: `2026-01-0${days}T00:00:00Z`,
    lastPlayed: null,
    playSeconds: 0,
    loader: null,
  } as Instance;
}

beforeEach(() => {
  settings.sort = "lastPlayed";
  settings.instanceView = "grid";
  settings.collapsedGroups = ["Build"];
  library.instances = [
    pack("Cedar", "Build", 2),
    { ...pack("Birch", null, 1), lastPlayed: "2026-04-04T00:00:00Z", playSeconds: 80 },
    { ...pack("Alder", "Build", 3), loader: { loader: "fabric", version: "0.16.0" } },
  ];
});

test("groups are ordered without changing the order in the library", () => {
  const view = new InstanceList();
  expect(view.featured).toBe("Birch");
  expect(view.played?.name).toBe("Birch");
  expect(view.groups.map(([name, group]) => [name, group.map((item) => item.name)])).toEqual([
    [null, ["Birch"]],
    ["Build", ["Alder", "Cedar"]],
  ]);
  expect(library.instances.map((item) => item.name)).toEqual(["Cedar", "Birch", "Alder"]);
});

test("search reveals collapsed groups temporarily and matches loaders and versions", () => {
  const view = new InstanceList();
  expect(view.collapsed("Build")).toBe(true);
  view.query = "  FABriC ";
  expect(view.featured).toBeNull();
  expect(view.collapsed("Build")).toBe(false);
  expect(view.groups[0][1].map((item) => item.name)).toEqual(["Alder"]);
  view.query = "buILD";
  expect(view.groups[0][1]).toHaveLength(2);
  view.query = "1.21";
  expect(view.groups).toHaveLength(2);
  view.query = "missing";
  expect(view.groups).toEqual([]);
  view.query = "  ";
  expect(view.collapsed("Build")).toBe(true);
  expect(view.featured).toBe("Birch");
});

test("sorting by time played or by name disables the featured tile", () => {
  library.instances[0].playSeconds = 120;
  settings.sort = "playTime";
  const view = new InstanceList();
  expect(view.featured).toBeNull();
  expect(view.groups[1][1][0].name).toBe("Cedar");
  settings.sort = "name";
  expect(new InstanceList().groups[1][1][0].name).toBe("Alder");
});
