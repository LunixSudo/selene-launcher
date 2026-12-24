import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

function file(kind: string, version: string, serverId?: string) {
  return loadProvider("JSON", `data/town/${kind}/gift.json`, version, serverId);
}

function entry(source: string) {
  return `{"pools":[{"entries":[{"type":"slots","slot_source":${source}}]}]}`;
}

test("slot entries follow the nested source type and its game version", async () => {
  const older = await file("loot_table", "1.21.10");
  const early = await file("loot_table", "1.21.11");
  const modern = await file("loot_table", "26.3");
  const range = entry('{"type":"slot_range","source":"cont|"}');
  expect(complete(older, entry('{"type":"sl|"}')).labels).toEqual([]);
  expect(complete(early, entry('{"type":"sl|"}')).labels).toEqual(["minecraft:slot_range"]);
  expect(complete(early, range).labels).toEqual([]);
  expect(complete(modern, range).labels).toEqual(["container"]);
  expect(
    complete(early, entry('{"type":"group","terms":[{"type":"slot_range","slots":"hotbar.|"}]}'))
      .labels,
  ).toContain("hotbar.*");
  expect(complete(modern, entry('{"type":"contents","component":"minecraft:bu|"}')).labels).toEqual(
    ["minecraft:bundle_contents"],
  );
  expect(
    complete(modern, entry('{"type":"filtered","item_filter":{"items":"diamond_sw|"}}')).labels,
  ).toContain("minecraft:diamond_sword");
  expect(
    complete(modern, entry('{"type":"limit_slots","slot_source":{"type":"emp|"}}')).labels,
  ).toEqual(["minecraft:empty"]);
});

test("typed predicates accept a number provider or a range of providers", async () => {
  const predicate = await file("predicate", "26.4.1");
  for (const [kind, field] of [
    ["int_value_check", "test"],
    ["float_value_check", "test"],
    ["time_check", "value"],
  ]) {
    const input = `{"type":"${kind}","${field}":`;
    expect(complete(predicate, `${input}{"type":"unif|"}}`).labels).toContain("minecraft:uniform");
    expect(complete(predicate, `${input}{"max":{"type":"co|"}}}`).labels).toContain(
      "minecraft:constant",
    );
  }
  expect(
    complete(predicate, '{"type":"entity_scores","scores":{"quest":{"min":{"type":"bi|"}}}}')
      .labels,
  ).toContain("minecraft:binomial");
  const level =
    '{"type":"random_chance_with_enchanted_bonus","enchanted_chance":{"type":"exponent","power":{"type":"lin|"}}}';
  expect(complete(predicate, level).labels).toEqual(["minecraft:linear"]);
  const older = await file("predicate", "1.21.10");
  expect(complete(older, level.replace('"type":"random', '"condition":"random')).labels).toEqual(
    [],
  );
});

test("standalone providers reuse the inline grammar and filter recursive references by registry", async () => {
  const read = vi.spyOn(local, "resources").mockResolvedValue({
    registries: {
      slot_source: ["town:gift", "town:hand", "#town:all"],
      context_int_provider: ["town:gift", "town:rolls"],
      context_float_provider: ["town:gift", "town:bonus"],
    },
    packs: {},
  });
  try {
    for (const kind of ["slot_source", "context_int_provider", "context_float_provider"]) {
      await file(kind, "26.2", "test");
    }
    expect(read).not.toHaveBeenCalled();
    const slot = await file("slot_source", "26.3", "test");
    expect(complete(slot, '{"type":"group","terms":"town:|"}').labels).toEqual(["town:hand"]);
    expect(complete(slot, '{"type":"group","terms":"#town:|"}').labels).toEqual(["#town:all"]);
    expect(complete(slot, '{"type":"contents","slot_source":"#town:|"}').labels).toEqual([]);
    const tags = await loadProvider("JSON", "data/town/tags/slot_source/kit.json", "26.3", "test");
    expect(complete(tags, '{"values":["town:ha|"]}').labels).toEqual(["town:hand"]);
    const number = await file("context_int_provider", "26.3", "test");
    expect(complete(number, '{"type":"add","inputs":["town:|"]}').labels).toEqual(["town:rolls"]);
    expect(complete(number, '{"type":"from_float","input":"town:g|"}').labels).toEqual([
      "town:gift",
    ]);
    const decimal = await file("context_float_provider", "26.4.1", "test");
    expect(complete(decimal, '{"type":"pow","base":"town:|"}').labels).toEqual(["town:bonus"]);
    expect(complete(decimal, '{"type":"from_int","input":{"type":"bin|"}}').labels).toEqual([
      "minecraft:binomial",
    ]);
    expect(read).toHaveBeenCalledTimes(4);
  } finally {
    read.mockRestore();
  }
});

test("slot sources accept short component names and complete nested item matches", async () => {
  const source = await file("slot_source", "26.4.1");
  expect(complete(source, '{"type":"contents","component":"bu|"}').text).toBe(
    '{"type":"contents","component":"minecraft:bundle_contents"}',
  );
  const filter = (value: string) =>
    complete(source, `{"type":"filtered","item_filter":${value}}`).labels;
  expect(filter('{"count":{"min":1,"m|":3}}')).toEqual(["max"]);
  expect(
    filter('{"predicates":{"container":{"items":{"contains":[{"items":"diamond_sw|"}]}}}}'),
  ).toContain("minecraft:diamond_sword");
  expect(
    filter('{"predicates":{"bundle_contents":{"items":{"count":[{"test":{"count":{"ma|":1}}}]}}}}'),
  ).toEqual(["max"]);
  expect(
    filter('{"predicates":{"potion_contents":{"effects":{"contains":[{"spe|":{}}]}}}}'),
  ).toContain("minecraft:speed");
  expect(
    filter(
      '{"predicates":{"potion_contents":{"effects":{"count":[{"test":{"minecraft:speed":{"ambient":t|}}}]}}}}',
    ),
  ).toEqual(["true"]);
  expect(filter('{"predicates":{"potion_contents":{"potions":"swif|"}}}')).toContain(
    "minecraft:swiftness",
  );
  expect(filter('{"predicates":{"potion_contents":"swif|"}}')).toEqual([]);
});

test("legacy loot predicates keep potion ids and use the registered component keys", async () => {
  const old = await file("loot_table", "1.21.11");
  const match = (value: string) =>
    complete(old, entry(`{"type":"filtered","item_filter":{"predicates":${value}}}`)).labels;
  expect(match('{"potion_contents":"swif|"}')).toContain("minecraft:swiftness");
  expect(match('{"potion_contents":{"eff|":{}}}')).toEqual([]);
  expect(match('{"minecraft:damage":{"durability":{"mi|":1}}}')).toEqual(["min"]);
  expect(match('{"villager/va|":{}}')).toEqual([]);
});
