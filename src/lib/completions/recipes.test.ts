import { expect, test } from "vitest";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

const recipe = "data/town/recipe/gear/hammer.json";
const oldRecipe = "data/town/recipes/gear/hammer.json";

test("component keys accept short ids and ignore keys already written in either form", async () => {
  const file = await loadProvider("JSON", recipe, "1.21.5");
  const prefix = '{"type":"crafting_shaped","result":{"id":"stick","components":{';
  expect(complete(file, `${prefix}"rar|":"rare"}}}`).text).toBe(
    `${prefix}"minecraft:rarity":"rare"}}}`,
  );
  expect(complete(file, `${prefix}"rarity":"rare","minecraft:rar|"}}}`).labels).toEqual([]);
  expect(complete(file, `${prefix}"minecraft:rarity":"rare","rar|"}}}`).labels).toEqual([]);
  expect(complete(file, `${prefix}"enchantments":{"sha|":2}}}}`).labels).toContain(
    "minecraft:sharpness",
  );
});

test("shaped recipe symbols are case-sensitive and can contain punctuation or non-Latin letters", async () => {
  const file = await loadProvider("JSON", recipe, "1.21.5");
  const prefix = '{"type":"crafting_shaped","pattern":["Aa#","Ж*+"],"key":{';
  for (const symbol of ["a", "A", "#", "*", "Ж", "+"])
    expect(complete(file, `${prefix}"${symbol}|":"stick"}}`).labels).toEqual([symbol]);
  expect(complete(file, `${prefix}"a":"stick","A|"}}`).labels).toEqual(["A"]);
  expect(complete(file, `${prefix}"Ж":"dia|"}}`).labels).toContain("minecraft:diamond");
});

test("item components inside a recipe reuse the version's registry and nested field names", async () => {
  const file = await loadProvider("JSON", recipe, "1.21.4");
  const newer = await loadProvider("JSON", recipe, "1.21.5");
  function component(key: string, value: string) {
    return `{"type":"crafting_shapeless","result":{"id":"minecraft:oak_stairs","components":{"minecraft:${key}":${value}}}}`;
  }
  expect(
    complete(file, component("suspicious_stew_effects", '[{"id":"regenerat|"}]')).labels,
  ).toContain("minecraft:regeneration");
  expect(
    complete(file, component("potion_contents", '{"custom_effects":[{"id":"spe|"}]}')).labels,
  ).toContain("minecraft:speed");
  expect(
    complete(file, component("potion_contents", '{"custom_effects":[{"amp|"}]}')).labels,
  ).toEqual(["amplifier"]);
  expect(complete(file, component("rarity", '"epo|"')).labels).toEqual([]);
  expect(complete(file, component("rarity", '"ep|"')).labels).toEqual(["epic"]);
  expect(complete(file, component("enchantments", '{"lev|"}')).labels).toEqual(["levels"]);
  expect(complete(newer, component("enchantments", '{"minecraft:sharp|":3}')).labels).toContain(
    "minecraft:sharpness",
  );
  expect(
    complete(file, component("enchantments", '{"levels":{"minecraft:sharp|":3}}')).labels,
  ).toContain("minecraft:sharpness");
  expect(complete(file, component("block_state", '{"facing":"ea|"}')).labels).toEqual(["east"]);
  expect(complete(file, component("custom_data", '{"color":"blu|"}')).labels).toEqual([]);
  expect(complete(file, component("unknown", '{"sound":"block|"}')).labels).toEqual([]);
});

test("recipe type and keys follow the version, serializer and remaining pattern symbols", async () => {
  const file = await loadProvider("JSON", recipe, "1.21.4");
  expect(complete(file, '{"type":"crafting_shap|"}').labels).toEqual([
    "minecraft:crafting_shaped",
    "minecraft:crafting_shapeless",
  ]);
  const shaped = '{"type":"minecraft:crafting_shaped", "pattern":["A B"," CA"]';
  expect(complete(file, `${shaped}, "key":{"A":"stick", "C":"shield", "|"}}`).labels).toEqual([
    "B",
  ]);
  expect(complete(file, `${shaped}, "key":{"A":"stick", "C":"shield", "|"}}`).text).toBe(
    `${shaped}, "key":{"A":"stick", "C":"shield", "B": }}`,
  );
  expect(complete(file, `${shaped}, "key":{"A":"#pla|"}}`).text).toBe(
    `${shaped}, "key":{"A":"#minecraft:planks"}}`,
  );
  expect(complete(file, `${shaped}, "category":"red|"}`).text).toBe(
    `${shaped}, "category":"redstone"}`,
  );
  expect(complete(file, `${shaped}, "ing|"}`).labels).toEqual([]);
  expect(complete(file, `${shaped}, "pat|"}`).labels).toEqual([]);
  expect(complete(file, `${shaped}, "show_notification": f|}`).text).toBe(
    `${shaped}, "show_notification": false}`,
  );
  expect(complete(file, '{"type":"smelting", "category":"fo|"}').labels).toEqual(["food"]);
  expect(complete(file, '{"type":"mod:shaped", "key":{"A":"stick|"}}').labels).toEqual([]);
  const old = await loadProvider("JSON", oldRecipe, "1.13");
  expect(complete(old, '{"type":"smel|"}').labels).toContain("minecraft:smelting");
  expect(complete(old, '{"type":"crafting_shaped", "cat|"}').labels).toEqual([]);
  expect(complete(old, '{"type":"blas|"}').labels).toEqual([]);
});

test("recipe ingredients transition from item and tag objects to strings in 1.21.2", async () => {
  const old = await loadProvider("JSON", recipe, "1.21.1");
  const current = await loadProvider("JSON", recipe, "1.21.2");
  const shape = '{"type":"crafting_shapeless", "ingredients":[';
  expect(complete(old, `${shape}{"i|"}]}`).labels).toEqual(["item"]);
  expect(complete(old, `${shape}{"tag":"pla|"}]}`).text).toBe(
    `${shape}{"tag":"minecraft:planks"}]}`,
  );
  expect(complete(old, `${shape}[{"item":"diamond_swo|"}]]}`).labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(complete(old, `${shape}"diamond_swo|"]}`).labels).toEqual([]);
  expect(complete(current, `${shape}{"item":"diamond_swo|"}]}`).labels).toEqual([]);
  expect(complete(current, `${shape}"#pla|"]}`).text).toBe(`${shape}"#minecraft:planks"]}`);
  expect(complete(current, `${shape}["stick","diamond_swo|"]]}`).labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(complete(current, `${shape}["#pla|"]]}`).labels).toEqual([]);
  expect(complete(current, '{"type":"smelting", "ingredient":"dia|"}').labels).toContain(
    "minecraft:diamond",
  );
  expect(complete(current, '{"type":"smelting", "group":"dia|"}').labels).toEqual([]);
});

test("the output stack uses the right ID field, count, and component keys for the recipe", async () => {
  const old = await loadProvider("JSON", oldRecipe, "1.20.4");
  const parts = await loadProvider("JSON", oldRecipe, "1.20.5");
  const shape = '{"type":"crafting_shaped","result":';
  const melt = '{"type":"smelting","result":';
  expect(complete(old, `${shape}{"i|"}}`).labels).toEqual(["item"]);
  expect(complete(old, `${shape}{"item":"diamond_swo|"}}`).labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(complete(parts, `${shape}{"i|"}}`).labels).toEqual(["id"]);
  expect(complete(parts, `${shape}{"id":"diamond_swo|"}}`).labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(complete(old, `${melt}"iron_ing|"}`).labels).toEqual(["minecraft:iron_ingot"]);
  expect(complete(parts, `${melt}"iron_ing|"}`).labels).toEqual([]);
  expect(complete(parts, `${melt}{"cou|"}}`).labels).toEqual([]);
  expect(complete(parts, `${shape}{"cou|"}}`).labels).toEqual(["count"]);
  expect(complete(parts, `${shape}{"components":{"minecraft:custom_na|": "name"}}}`).text).toBe(
    `${shape}{"components":{"minecraft:custom_name": "name"}}}`,
  );
  expect(complete(parts, `${shape}{"id":"#pla|"}}`).labels).toEqual([]);
});

test("smithing and brewing only suggest ingredients and components supported by the game", async () => {
  const before = await loadProvider("JSON", recipe, "1.21.4");
  const after = await loadProvider("JSON", recipe, "1.21.5");
  const smith = '{"type":"smithing_trim","pattern":"se|"}';
  expect(complete(before, smith).labels).toEqual([]);
  expect(complete(after, smith).labels).toContain("minecraft:sentry");
  expect(complete(before, '{"type":"smithing_transform","base":"diamond_swo|"}').labels).toEqual([
    "minecraft:diamond_sword",
  ]);
  expect(complete(before, '{"type":"crafting_transmute","result":"emer|"}').labels).toContain(
    "minecraft:emerald",
  );
  expect(complete(after, '{"type":"crafting_transmute","result":{"id":"emer|"}}').labels).toContain(
    "minecraft:emerald",
  );
  const latest = await loadProvider("JSON", recipe, "26.4.1");
  expect(complete(before, '{"type":"brew|"}').labels).toEqual([]);
  expect(complete(latest, '{"type":"brew|"}').labels).toEqual(["minecraft:brewing"]);
  expect(complete(latest, '{"type":"brewing","reagent":{"item":"glowstone_du|"}}').labels).toEqual([
    "minecraft:glowstone_dust",
  ]);
  expect(
    complete(latest, '{"type":"brewing","input":{"potion_contents":{"potions":"swift|"}}}').labels,
  ).toContain("minecraft:swiftness");
  expect(
    complete(
      latest,
      '{"type":"brewing","output":{"components":{"minecraft:potion_contents":{"potion":"strong_sw|"}}}}',
    ).labels,
  ).toContain("minecraft:strong_swiftness");
});
