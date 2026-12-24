import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

function file(kind: string, version: string, serverId?: string) {
  return loadProvider("JSON", `data/town/${kind}/shop.json`, version, serverId);
}

test("trade sets use available offers and their own sequence names", async () => {
  const early = await file("trade_set", "1.21.11");
  const trade = await file("trade_set", "26.1");
  const offers = '{"trades":"#minecraft:farmer/level_|"}';
  expect(complete(early, offers).labels).toEqual([]);
  expect(complete(trade, offers).labels).toContain("#minecraft:farmer/level_1");
  expect(complete(trade, '{"trades":["#minecraft:farmer/level_|"]}').labels).toEqual([]);
  expect(complete(trade, '{"random_sequence":"trade_set/farmer/level_|"}').labels).toContain(
    "minecraft:trade_set/farmer/level_1",
  );
  expect(complete(trade, '{"allow_duplicates":f|}').text).toBe('{"allow_duplicates":false}');
  expect(complete(trade, '{"amount":{"type":"uni|"}}').labels).toContain("minecraft:uniform");
});

test("merchant items, costs, and modifiers follow the trade definition of each release", async () => {
  const first = await file("villager_trade", "26.1");
  const old = await file("villager_trade", "26.2");
  const modern = await file("villager_trade", "26.3");
  const trade = '{"given_item_modif|":{}}';
  expect(complete(first, trade).labels).toEqual(["given_item_modifiers"]);
  expect(complete(old, trade).labels).toEqual(["given_item_modifiers"]);
  expect(complete(modern, trade).labels).toEqual(["given_item_modifier"]);
  for (const version of [first, old, modern]) {
    expect(complete(version, '{"wants":{"id":"emer|"}}').labels).toContain("minecraft:emerald");
    expect(complete(version, '{"additional_wants":{"count":{"type":"uni|"}}}').labels).toContain(
      "minecraft:uniform",
    );
    expect(
      complete(version, '{"gives":{"components":{"minecraft:enchantments":{"sha|":2}}}}').labels,
    ).toContain("minecraft:sharpness");
    expect(complete(version, '{"double_trade_price_enchantments":"men|"}').labels).toContain(
      "minecraft:mending",
    );
  }
  expect(complete(old, '{"given_item_modifiers":[{"function":"fil|"}]}').labels).toContain(
    "minecraft:filtered",
  );
  expect(
    complete(
      modern,
      '{"given_item_modifier":{"type":"filtered","item_filter":{"predicates":{"map_|":{}}}}}',
    ).labels,
  ).toContain("minecraft:map_id");
  expect(
    complete(
      first,
      '{"given_item_modifiers":[{"function":"filtered","item_filter":{"predicates":{"dyed_|":{}}}}]}',
    ).labels,
  ).toContain("minecraft:dyed_color");
  expect(complete(modern, '{"merchant_predicate":{"type":"entity_prop|"}}').labels).toContain(
    "minecraft:entity_properties",
  );
});

test("trades allow local offers, and require inline values at restricted fields", async () => {
  const read = vi.spyOn(local, "resources").mockResolvedValue({
    registries: {
      villager_trade: ["town:tools", "#town:all"],
      item_modifier: ["town:bonus"],
      context_int_provider: ["town:count"],
      context_float_provider: ["town:discount"],
    },
    packs: {},
  });
  try {
    const set = await file("trade_set", "26.4.1", "test");
    const trade = await file("villager_trade", "26.4.1", "test");
    expect(complete(set, '{"trades":"town:|"}').labels).toEqual(["town:tools"]);
    expect(complete(set, '{"trades":"#town:|"}').labels).toEqual(["#town:all"]);
    for (const field of ["max_uses", "xp", "reputation_discount", "given_item_modifier"]) {
      expect(complete(trade, `{"${field}":"town:|"}`).labels).toEqual([]);
    }
    expect(complete(trade, '{"wants":{"count":"town:|"}}').labels).toEqual([]);
    expect(complete(trade, '{"max_uses":{"type":"add","inputs":["town:|"]}}').labels).toEqual([
      "town:count",
    ]);
  } finally {
    read.mockRestore();
  }
});

test("trade modifiers keep their own format, including filters within lists", async () => {
  const modern = await file("villager_trade", "26.4.1");
  const old = await file("villager_trade", "26.1");
  const maps =
    '{"given_item_modifiers":[{"function":"exploration_map","destination":"on_jungle_ex|"}]}';
  expect(complete(old, maps).labels).toContain("minecraft:on_jungle_explorer_maps");
  const filter =
    '{"given_item_modifiers":[{"function":"filtered","on_fail":{"function":"disc|"}}]}';
  expect(complete(old, filter).labels).toEqual(["minecraft:discard"]);
  const enchant =
    '{"given_item_modifier":[{"type":"enchant_randomly","include_additional_cost_component":t|}]}';
  expect(complete(modern, enchant).labels).toEqual(["true"]);
  const shop =
    '{"merchant_predicate":{"type":"entity_properties","predicate":{"minecraft:predicates":{"minecraft:villager/variant":["swa|"]}}}}';
  expect(complete(modern, shop).labels).toEqual(["minecraft:swamp"]);
  expect(
    complete(
      modern,
      '{"given_item_modifier":[{"type":"exploration_map","destination":"#on_jungle_py|"}]}',
    ).labels,
  ).toContain("#minecraft:on_jungle_pyramid_maps");
});
