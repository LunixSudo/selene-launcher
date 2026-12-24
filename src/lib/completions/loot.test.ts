import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { releaseOrder } from "#lib/minecraft/registries.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

function file(kind: string, version: string, serverId?: string) {
  const folder = releaseOrder.compare(version, "1.21") < 0 ? `${kind}s` : kind;
  return loadProvider(
    "JSON",
    `world/datapacks/demo/data/town/${folder}/gift.json`,
    version,
    serverId,
  );
}

function entries(value: string) {
  return `{"pools":[{"rolls":1,"entries":[${value}]}]}`;
}

test("loot entry suggestions follow the selected type through composite children", async () => {
  const provider = await file("loot_table", "1.21.4");
  const child = (body: string) =>
    entries(`{"type":"minecraft:alternatives","children":[{${body}}]}`);
  expect(complete(provider, child('"type":"it|"')).labels).toContain("minecraft:item");
  expect(complete(provider, child('"name":"dia|bad","type":"item","weight":3')).text).toBe(
    child('"name":"minecraft:diamond","type":"item","weight":3'),
  );
  expect(complete(provider, child('"type":"item","qu|":4')).text).toBe(
    child('"type":"item","quality":4'),
  );
  expect(complete(provider, child('"type":"item","name":"#pl|"')).labels).toEqual([]);
  expect(complete(provider, child('"type":"tag","name":"plan|"')).labels).toContain(
    "minecraft:planks",
  );
  expect(complete(provider, child('"type":"tag","expand":t|')).text).toBe(
    child('"type":"tag","expand":true'),
  );
  for (const kind of [
    "town:item",
    "alternatives",
    "empty",
    "dynamic",
    "constructor",
    "__proto__",
  ]) {
    expect(complete(provider, child(`"type":"${kind}","name":"dia|"`)).labels).toEqual([]);
  }
});

test("loot table references moved from name to value, then gained lists and tags", async () => {
  for (const [v, key] of [
    ["1.13", "name"],
    ["1.20.4", "name"],
    ["1.20.5", "value"],
    ["1.21.4", "value"],
    ["26.3", "value"],
  ] as const) {
    const provider = await file("loot_table", v);
    const ref = (k: string, value: string) => entries(`{"type":"loot_table","${k}":${value}}`);
    expect(complete(provider, ref(key, '"chests/ab|"')).labels, v).toContain(
      "minecraft:chests/abandoned_mineshaft",
    );
    expect(
      complete(provider, ref(key === "name" ? "value" : "name", '"chests/ab|"')).labels,
      v,
    ).toEqual([]);
    const nested = complete(provider, ref("value", '["chests/ab|"]')).labels;
    expect(nested.length > 0, v).toBe(v === "26.3");
    const inline = complete(
      provider,
      ref("value", entries('{"type":"item","name":"emer|"}')),
    ).labels;
    expect(inline.length > 0, v).toBe(key === "value");
  }
});

test("pool keys, conditions and modifiers match the server data pack format", async () => {
  for (const [v, modern] of [
    ["1.20.4", false],
    ["1.21.11", false],
    ["26.2", false],
    ["26.3", true],
    ["26.4.1", true],
  ] as const) {
    const provider = await file("loot_table", v);
    const fields = complete(provider, '{"pools":[{"entries":[],"|"}]}').labels;
    expect(fields, v).toContain(modern ? "condition" : "conditions");
    expect(fields, v).toContain(modern ? "modifier" : "functions");
    expect(fields, v).not.toContain(modern ? "conditions" : "condition");
    expect(fields, v).not.toContain(modern ? "functions" : "modifier");
    expect(fields).not.toContain("entries");
    const condition = modern
      ? '"condition":{"type":"weather_check","raining":t|}'
      : '"conditions":[{"condition":"weather_check","raining":t|}]';
    expect(complete(provider, entries(`{"type":"item",${condition}}`)).text, v).toContain(
      '"raining":true',
    );
    const modifier = modern
      ? '"modifier":{"type":"set_count","add":f|}'
      : '"functions":[{"function":"set_count","add":f|}]';
    expect(complete(provider, entries(`{"type":"item",${modifier}}`)).text, v).toContain(
      '"add":false',
    );
  }
  const old = await file("loot_table", "1.13");
  expect(complete(old, '{"|"}').labels).toEqual(["pools"]);
  const latest = await file("loot_table", "26.4.1");
  expect(complete(latest, '{"type":"command_pre|"}').labels).toContain(
    "minecraft:command_predicate",
  );
  expect(complete(latest, entries('{"type":"tag","items":"#pla|"}')).labels).toContain(
    "#minecraft:planks",
  );
  expect(complete(latest, entries('{"type":"tag","items":["dia|"]}')).labels).toContain(
    "minecraft:diamond",
  );
  expect(complete(latest, entries('{"type":"tag","name":"pla|"}')).labels).toEqual([]);
});

test("predicates and item modifiers support versioned nested values and components", async () => {
  const pred = await file("predicate", "1.21.4");
  expect(complete(pred, '[{"condition":"inverted","term":{"condition":"mat|"}}]').labels).toContain(
    "minecraft:match_tool",
  );
  expect(
    complete(
      pred,
      '{"condition":"block_state_property","block":"oak_log","properties":{"axis":"y|"}}',
    ).text,
  ).toContain('"axis":"y"');
  expect(complete(pred, '{"condition":"entity_properties","entity":"attac|"}').labels).toContain(
    "attacker",
  );
  expect(complete(pred, '{"condition":"entity_properties","entity":"kill|"}').labels).toEqual([]);
  const latest = await file("predicate", "26.4.1");
  expect(complete(latest, '{"type":"inverted","term":"tool/can_sil|"}').labels).toEqual([
    "minecraft:tool/can_silk_touch",
  ]);
  expect(complete(latest, '{"condition":"inverted","term":"tool/|"}').labels).toEqual([]);
  const modifier = await file("item_modifier", "1.21.4");
  expect(complete(modifier, '[{"function":"set_item","item":"appl|"}]').labels).toContain(
    "minecraft:apple",
  );
  expect(
    complete(modifier, '{"function":"set_components","components":{"max_st|"}}').labels,
  ).toContain("minecraft:max_stack_size");
  expect(
    complete(modifier, '{"function":"set_enchantments","enchantments":{"sha|"}}').labels,
  ).toContain("minecraft:sharpness");
  expect(
    complete(
      modifier,
      '{"function":"sequence","functions":[{"function":"set_potion","id":"heali|"}]}',
    ).labels,
  ).toContain("minecraft:healing");
  expect(
    complete(modifier, '{"function":"enchant_randomly","options":"#on_random|"}').labels,
  ).toContain("#minecraft:on_random_loot");
  expect(
    complete(modifier, '{"function":"enchant_randomly","enchantments":["sha|"]}').labels,
  ).toEqual([]);
});

test("rolls and bonus rolls distinguish integer and floating point providers", async () => {
  const old = await file("loot_table", "1.21.4");
  const latest = await file("loot_table", "26.4.1");
  const rolls = (key: string, body: string) => `{"pools":[{"${key}":${body}}]}`;
  for (const key of ["rolls", "bonus_rolls"]) {
    expect(complete(old, rolls(key, '{"type":"unif|"}')).labels).toEqual(["minecraft:uniform"]);
    expect(complete(old, rolls(key, '{"type":"from_|"}')).labels).toEqual([]);
    expect(complete(latest, rolls(key, '{"type":"from_|"}')).labels).toEqual([
      key === "rolls" ? "minecraft:from_float" : "minecraft:from_int",
    ]);
  }
  expect(
    complete(latest, rolls("rolls", '{"type":"conditional","condition":{"type":"random_ch|"}}'))
      .labels,
  ).toContain("minecraft:random_chance");
  expect(
    complete(latest, rolls("rolls", '{"type":"uniform","min":"brewing/uses|"}')).labels,
  ).toContain("minecraft:brewing/uses_default");
  expect(
    complete(latest, rolls("bonus_rolls", '{"type":"from_int","input":{"type":"bin|"}}')).labels,
  ).toContain("minecraft:binomial");
  expect(complete(latest, rolls("bonus_rolls", '"brewing/uses|"')).labels).toEqual([]);
});

test("server references exclude the current file, respect namespaces and avoid unrelated requests", async () => {
  const read = vi.spyOn(local, "resources").mockResolvedValue({
    registries: {
      loot_table: ["town:gift", "town:trade", "#town:events"],
      predicate: ["town:gift", "town:frost"],
      item_modifier: ["town:gift", "town:level"],
    },
    packs: {},
  });
  try {
    for (const [path, v] of [
      ["cfg/loot_table/other.json", "1.21"],
      ["data/town/loot_tables/gift.json", "1.21"],
      ["data/town/item_modifiers/a.json", "1.16.5"],
      ["data/town/predicates/a.json", "1.14.4"],
    ] as const) {
      await loadProvider("JSON", path, v, "other");
    }
    expect(read).not.toHaveBeenCalled();
    const table = await file("loot_table", "26.3", "home");
    expect(complete(table, entries('{"type":"loot_table","value":"town:|"}')).labels).toEqual([
      "town:trade",
    ]);
    expect(complete(table, entries('{"type":"loot_table","value":"#town:|"}')).labels).toEqual([
      "#town:events",
    ]);
    expect(complete(table, '{"modifier":"town:|"}').labels).toEqual(["town:gift", "town:level"]);
    const pred = await file("predicate", "1.21.4", "home");
    expect(complete(pred, '{"condition":"reference","name":"town:|"}').labels).toEqual([
      "town:frost",
    ]);
    const modifier = await file("item_modifier", "26.3", "home");
    expect(complete(modifier, '{"type":"sequence","functions":["town:|"]}').labels).toEqual([
      "town:level",
    ]);
    expect(
      complete(modifier, '{"type":"set_loot_table","loot_table_id":"town:|"}').labels,
    ).toContain("town:gift");
    expect(read).toHaveBeenCalledTimes(3);
  } finally {
    read.mockRestore();
  }
});
