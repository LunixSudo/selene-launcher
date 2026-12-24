import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

const items = "world/datapacks/demo/data/town/tags/item/gems.json";

test("item tag values complete whole identifiers and keep commas, quotation marks and newlines", async () => {
  const provider = await loadProvider("JSON", items, "1.21.4");
  const first = complete(
    provider,
    '{\n  "values": ["stick", "minecraft:diamond_swo|x", "#minecraft:axes"]\n}',
  );
  expect(first.text).toBe(
    '{\n  "values": ["stick", "minecraft:diamond_sword", "#minecraft:axes"]\n}',
  );
  expect(complete(provider, '{"values":["diamond_swo|').text).toBe(
    '{"values":["minecraft:diamond_sword"',
  );
  expect(complete(provider, '{"values":[diamond_swo|]}').text).toBe(
    '{"values":["minecraft:diamond_sword"]}',
  );
  expect(complete(provider, '{"values":["#minecraft:pla|"]}').labels).toContain(
    "#minecraft:planks",
  );
  expect(complete(provider, '{"values":["#pla|"]}').text).toBe('{"values":["#minecraft:planks"]}');
  expect(complete(provider, '{"values":[|]}').labels).toEqual([]);
  expect(complete(provider, '{"values":[|]}', true).labels).toContain("minecraft:diamond");
});

test("tag values respect registry, folder conventions, version and tag identity", async () => {
  const cases = [
    ["1.13", "fluids", "flowing_w", "flowing_water"],
    ["1.20.4", "items", "diamond_swo", "diamond_sword"],
    ["1.21.4", "item", "mace", "mace"],
    ["1.21.4", "block", "cherry_pla", "cherry_planks"],
    ["1.21.4", "entity_type", "breez", "breeze"],
    ["1.21.4", "worldgen/biome", "cherry_gr", "cherry_grove"],
    ["26.4.1", "game_event", "block_att", "block_attach"],
    ["26.4.1", "block_sound_set", "bamboo_wo", "bamboo_wood"],
  ] as const;
  for (const [version, kind, prefix, value] of cases) {
    const path = `data\\minecraft\\tags\\${kind}\\extra.json`;
    const provider = await loadProvider("JSON", path, version);
    expect(complete(provider, `{"values":["${prefix}|"]}`).labels, path).toContain(
      `minecraft:${value}`,
    );
  }
  for (const [version, kind, prefix] of [
    ["1.20.4", "items", "mace"],
    ["1.20.4", "item", "diamond_swo"],
    ["1.21.4", "items", "diamond_swo"],
    ["1.21.4", "block", "diamond_swo"],
    ["26.4.1", "fluid", "flowing_w"],
    ["1.21.4", "item", "#minecraft:planks"],
  ] as const) {
    const path = `data/minecraft/tags/${kind}/planks.json`;
    const provider = await loadProvider("JSON", path, version);
    expect(complete(provider, `{"values":["${prefix}|"]}`).labels, path).toEqual([]);
  }
});

test("completing a JSON key preserves its value, separator, indentation and the next key", async () => {
  const provider = await loadProvider("JSON", items, "1.21.4");
  for (const [source, expected] of [
    ["{repl|:true}", '{"replace":true}'],
    ['{"rep|lace"\n :false, "values":[]}', '{"replace"\n :false, "values":[]}'],
    ['{"val|"\n  : ["stone"]}', '{"values"\n  : ["stone"]}'],
    ['{re|pl: true, "values":[]}', '{"replace": true, "values":[]}'],
  ] as const)
    expect(complete(provider, source).text, source).toBe(expected);
  for (const text of ['{"rep| extra":true}', '{"repl|\\u0061ce":false}', '{"note":"x, repl|"}'])
    expect(complete(provider, text, true).labels, text).toEqual([]);
});

test("optional tag records are available since 1.16.2 and use their own keys", async () => {
  const provider = await loadProvider("JSON", items, "1.21.4");
  expect(complete(provider, '{"values":[{"id":"minecraft:diamond", "req|"}]}').text).toBe(
    '{"values":[{"id":"minecraft:diamond", "required": }]}',
  );
  expect(
    complete(provider, '{"values":[{"required":false, "id":"minecrAft:emer|"}]}').labels,
  ).toContain("minecraft:emerald");
  expect(complete(provider, '{"values":[{"id":"#pla|","required":false}]}').text).toBe(
    '{"values":[{"id":"#minecraft:planks","required":false}]}',
  );
  expect(complete(provider, '{"values":[{"id":"diamond", "required": f|}]}').text).toBe(
    '{"values":[{"id":"diamond", "required": false}]}',
  );
  expect(complete(provider, '{"replace": tr|, "values":[]}').text).toBe(
    '{"replace": true, "values":[]}',
  );
  for (const [version, allowed] of [
    ["1.16.1", false],
    ["1.16.2", true],
  ] as const) {
    const older = await loadProvider("JSON", "data/minecraft/tags/items/tiny.json", version);
    expect(complete(older, '{"values":[{"id":"stic|"}]}').labels.includes("minecraft:stick")).toBe(
      allowed,
    );
  }
});

test("tag completion ignores other properties, nested arrays, repeated IDs and invalid string fragments", async () => {
  const provider = await loadProvider("JSON", items, "1.21.4");
  for (const text of [
    '{"note":"dia|"}',
    '{"values":[{"other":"dia|"}]}',
    '{"other":{"values":["dia|"]}}',
    '{"values":[["dia|"]]}',
    '{"replace":"f|"}',
    '{"values":["minecraft:dia| and text"]}',
    '{"values":["minecraft:stone"|]}',
    '{"values":["diamond_sword", "minecraft:diamond_swo|"]}',
    '{"values":[{"id":"minecraft:diamond_sword"},"diamond_swo|"]}',
    '{"values":["#minecraft:planks", "#pla|"]}',
  ])
    expect(complete(provider, text, true).labels, text).toEqual([]);
});

test("each data pack borrows only its own server resources, even when the response arrives late", async () => {
  const first = Promise.withResolvers<Awaited<ReturnType<typeof local.resources>>>();
  const read = vi.spyOn(local, "resources").mockImplementation(async (id) =>
    id === "first"
      ? first.promise
      : {
          registries: { function: ["tools:spawn", "#town:welcome", "#town:jump"] },
          packs: {},
        },
  );
  try {
    await loadProvider("JSON", "fabric.mod.json", "1.21.4", "none");
    await loadProvider("JSON", "settings/tags/item/gems.json", "1.21.4", "none");
    expect(read).not.toHaveBeenCalled();
    const path = "data/town/tags/function/welcome.json";
    const a = await loadProvider("JSON", path, "1.21.4", "first");
    const b = await loadProvider("JSON", path, "1.21.4", "second");
    expect(complete(b, '{"values":["tools:sp|"]}').text).toBe('{"values":["tools:spawn"]}');
    expect(complete(b, '{"values":["#town:|"]}').labels).toEqual(["#town:jump"]);
    first.resolve({ registries: { function: ["tools:speed"] }, packs: {} });
    await first.promise;
    await vi.waitFor(() =>
      expect(complete(a, '{"values":["tools:sp|"]}').labels).toEqual(["tools:speed"]),
    );
    expect(complete(b, '{"values":["tools:sp|"]}').labels).toEqual(["tools:spawn"]);
    expect(read).toHaveBeenCalledTimes(2);
  } finally {
    read.mockRestore();
  }
});
