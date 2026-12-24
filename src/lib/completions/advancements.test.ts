import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { releaseOrder } from "#lib/minecraft/registries.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

function advancement(version: string, serverId?: string) {
  const name = releaseOrder.compare(version, "1.21") >= 0 ? "advancement" : "advancements";
  return loadProvider("JSON", `world/datapacks/demo/data/town/${name}/ore.json`, version, serverId);
}

function criterion(trigger: string, conditions: string) {
  return `{"criteria":{"ore":{"trigger":"${trigger}","conditions":${conditions}}}}`;
}

test("advancements complete parents, reward IDs and references to this server’s functions", async () => {
  const read = vi.spyOn(local, "resources").mockResolvedValue({
    registries: {
      advancement: ["town:ore", "town:tools"],
      function: ["#town:all", "town:prize"],
      loot_table: ["town:cache"],
    },
    packs: {},
  });
  try {
    const file = await advancement("1.21.4", "server");
    expect(complete(file, '{"parent":"story/ro|"}').labels).toContain("minecraft:story/root");
    expect(complete(file, '{"parent":"town:|"}').labels).toEqual(["town:tools"]);
    expect(complete(file, '{"rewards":{"function":"|"}}').labels).toEqual(["town:prize"]);
    expect(complete(file, '{"rewards":{"recipes":["diamond_swo|"]}}').labels).toContain(
      "minecraft:diamond_sword",
    );
    expect(complete(file, '{"rewards":{"loot":["town:ca|"]}}').labels).toEqual(["town:cache"]);
    expect(complete(file, '{"rewards":{"loot":["chests/si|"]}}').labels).toContain(
      "minecraft:chests/simple_dungeon",
    );
  } finally {
    read.mockRestore();
  }
});

test("requirements suggest literal criterion names from the current file only", async () => {
  const file = await advancement("1.21.4");
  const prefix =
    '{"criteria":{"town:mine.ore":{"trigger":"tick"},"find.ore":{"trigger":"tick"}},"requirements":';
  expect(complete(file, `${prefix}[["town:mi|"]]}`).text).toBe(`${prefix}[["town:mine.ore"]]}`);
  expect(complete(file, `${prefix}[["find.ore","|"]]}`).labels).toEqual(["town:mine.ore"]);
  expect(complete(file, `${prefix}["|"]}`).labels).toEqual([]);
  expect(complete(file, '{"criteria":{"name":{"trigger":"inven|"}}}').labels).toContain(
    "minecraft:inventory_changed",
  );
  expect(complete(file, '{"criteria":{"name":{"trigger":"|"}}}').labels).toContain(
    "minecraft:impossible",
  );
});

test("display fields respect the icon migration and leave free-form text alone", async () => {
  const old = await advancement("1.19.4");
  const file = await advancement("1.20.5");
  expect(complete(old, '{"sen|"}').labels).toEqual([]);
  expect(complete(file, '{"sen|"}').labels).toEqual(["sends_telemetry_event"]);
  expect(complete(file, '{"display":{"show_toast":fa|}}').text).toBe(
    '{"display":{"show_toast":false}}',
  );
  expect(complete(file, '{"display":{"frame":"cha|"}}').labels).toEqual(["challenge"]);
  expect(complete(old, '{"display":{"icon":{"i|"}}}').labels).toEqual(["item"]);
  expect(complete(file, '{"display":{"icon":{"i|"}}}').labels).toEqual(["id"]);
  expect(complete(old, '{"display":{"icon":{"item":"diam|"}}}').labels).toContain(
    "minecraft:diamond",
  );
  expect(complete(file, '{"display":{"icon":{"id":"diam|"}}}').labels).toContain(
    "minecraft:diamond",
  );
  expect(complete(file, '{"display":{"icon":{"components":{"rarity":"ep|"}}}}').labels).toEqual([
    "epic",
  ]);
  for (const text of [
    '{"display":{"title":"diam|"}}',
    '{"display.icon":{"id":"dia|"}}',
    '{"display":{"icon":{"item":"dia|"}}}',
    '{"criteria":{"x":{"conditions":{"item":"dia|"}}}}',
  ])
    expect(complete(file, text).labels, text).toEqual([]);
});

test("only fields supported by this trigger and version are suggested", async () => {
  const old = await advancement("1.20.4");
  const file = await advancement("1.21.4");
  const newer = await advancement("26.4.1");
  expect(complete(old, '{"criteria":{"x":{"trigger":"killed_by_|"}}}').labels).toEqual([
    "minecraft:killed_by_crossbow",
  ]);
  expect(complete(file, '{"criteria":{"x":{"trigger":"killed_by_|"}}}').labels).toEqual([
    "minecraft:killed_by_arrow",
  ]);
  expect(complete(file, criterion("recipe_unlocked", '{"rec|"}')).labels).toEqual(["recipe"]);
  expect(complete(newer, criterion("recipe_unlocked", '{"rec|"}')).labels).toEqual(["recipes"]);
  expect(complete(file, criterion("recipe_unlocked", '{"recipe":"diamond_swo|"}')).labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(
    complete(newer, criterion("recipe_unlocked", '{"recipes":["diamond_swo|"]}')).labels,
  ).toEqual(["minecraft:diamond_sword"]);
  expect(complete(file, criterion("changed_dimension", '{"to":"the_n|"}')).labels).toEqual([
    "minecraft:the_nether",
  ]);
  for (const event of ["mod:recipe_unlocked", "inventory_changed", "impossible", "__proto__"])
    expect(complete(file, criterion(event, '{"recipe":"diamond_swo|"}')).labels, event).toEqual([]);
});

test("item predicates support old, list-only and tag-aware formats without mixing them", async () => {
  for (const [version, valid, invalid] of [
    ["1.16.5", '{"item":"dia|"}', '{"items":["dia|"]}'],
    ["1.17", '{"items":["dia|"]}', '{"items":"dia|"}'],
    ["1.20.4", '{"tag":"pla|"}', '{"items":"#pla|"}'],
    ["1.20.5", '{"items":"#pla|"}', '{"tag":"pla|"}'],
    ["1.21.4", '{"items":["dia|"]}', '{"items":["#pla|"]}'],
  ] as const) {
    const file = await advancement(version);
    const check = (item: string) =>
      complete(file, criterion("inventory_changed", `{"items":[${item}]}`)).labels;
    expect(check(valid), version).toContain(
      valid.includes("pla")
        ? valid.includes("#")
          ? "#minecraft:planks"
          : "minecraft:planks"
        : "minecraft:diamond",
    );
    expect(check(invalid), version).toEqual([]);
  }
});

test("quest items resolve enchantments under the matching game's component predicate", async () => {
  for (const [version, key] of [
    ["1.20.5", "enchantment"],
    ["1.21", "enchantments"],
  ] as const) {
    const file = await advancement(version);
    const query = (field: string) =>
      complete(
        file,
        criterion(
          "consume_item",
          `{"item":{"predicates":{"minecraft:enchantments":[{${field}}]}}}`,
        ),
      ).labels;
    expect(query('"ench|"')).toEqual([key]);
    expect(query(`"${key}":"sharp|"`)).toContain("minecraft:sharpness");
    expect(query('"other":"sharp|"')).toEqual([]);
  }
});

test("entity predicates resolve mobs and locations through nested conditions for each version", async () => {
  for (const [version, block, expected] of [
    ["1.15", '{"type":"zomb|"}', "zombie"],
    ["1.18.2", '[{"condition":"entity_properties","predicate":{"type":"zomb|"}}]', "zombie"],
    [
      "1.20.5",
      '[{"condition":"inverted","term":{"condition":"entity_properties","predicate":{"location":{"biomes":"cherry_g|"}}}}]',
      "cherry_grove",
    ],
    [
      "1.21.4",
      '[{"condition":"all_of","terms":[{"condition":"entity_properties","predicate":{"type_specific":{"type":"wolf","variant":"snow|"}}}]}]',
      "snowy",
    ],
    [
      "26.2",
      '[{"condition":"entity_properties","predicate":{"minecraft:entity_type":"zomb|"}}]',
      "zombie",
    ],
    [
      "26.3",
      '{"type":"entity_properties","predicate":{"minecraft:entity_type":"zomb|"}}',
      "zombie",
    ],
  ] as const) {
    const file = await advancement(version);
    expect(
      complete(file, criterion("player_killed_entity", `{"entity":${block}}`)).labels,
      version,
    ).toContain(`minecraft:${expected}`);
  }
  const file = await advancement("26.4.1");
  for (const value of [
    '{"type":"mod:entity_properties","predicate":{"entity_type":"zomb|"}}',
    '{"condition":"entity_properties","predicate":{"entity_type":"zomb|"}}',
    '{"type":"location_check","predicate":{"entity_type":"zomb|"}}',
  ])
    expect(
      complete(file, criterion("player_killed_entity", `{"entity":${value}}`)).labels,
      value,
    ).toEqual([]);
});

test("block predicates resolve property keys and values only for the selected block", async () => {
  const file = await advancement("1.21.4");
  const check = (block: string, field: string) =>
    complete(file, criterion("enter_block", `{"block":"${block}","state":{${field}}}`)).labels;
  expect(check("minecraft:oak_stairs", '"fac|"')).toEqual(["facing"]);
  expect(check("oak_stairs", '"facing":"ea|"')).toEqual(["east"]);
  expect(check("cobblestone", '"facing":"ea|"')).toEqual([]);
  expect(check("mod:oak_stairs", '"facing":"ea|"')).toEqual([]);
});

test("pottery decorations use item identifiers in old display stacks", async () => {
  const file = await advancement("1.20.5");
  const input =
    '{"display":{"icon":{"id":"decorated_pot","components":{"minecraft:pot_decorations":["bri|"]}}}}';
  expect(complete(file, input).labels).toContain("minecraft:brick");
});

test("damage tag checks accept explicit types and hash-prefixed tags starting with 26.3", async () => {
  for (const [version, prefix] of [
    ["26.2", ""],
    ["26.3", "#"],
    ["26.4.1", "#"],
  ] as const) {
    const file = await advancement(version);
    const check = (filter: string) =>
      complete(
        file,
        criterion("player_killed_entity", `{"killing_blow":{"tags":[{"id":${filter}}]}}`),
      ).labels;
    expect(check(`"${prefix}is_project|"`)).toContain(`${prefix}minecraft:is_projectile`);
    expect(check('["arro|"]')).toEqual(prefix ? ["minecraft:arrow"] : []);
    expect(check('["#is_project|"]')).toEqual([]);
  }
});
