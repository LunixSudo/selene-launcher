import { expect, test, vi } from "vitest";
import { local } from "#lib/local-servers.ts";
import { loadProvider } from "./index.ts";
import { complete } from "./test-json.ts";

async function pack(version: string, folder = "world/datapacks") {
  const provider = await loadProvider("JSON", `${folder}/demo/pack.mcmeta`, version, "test");
  return (source: string) => complete(provider, source, true);
}

test("metadata uses the pack kind and game version without reading world resources", async () => {
  const read = vi.spyOn(local, "resources");
  try {
    const data = await pack("1.21.4");
    const resource = await pack("1.21.4", "ResourcePacks");
    expect(data('{"pack":{"pack_format":6|3}}').text).toBe('{"pack":{"pack_format":61}}');
    expect(resource('{"pack":{"pack_format":|}}').text).toBe('{"pack":{"pack_format":46}}');
    expect(data('{"pack":{"pack_format":"6|"}}').labels).toEqual([]);
    expect(data('{"pack":{"description":"6|"}}').labels).toEqual([]);
    expect(data('{"pack":{"description":"Test",|}}').labels).toEqual([
      "pack_format",
      "supported_formats",
    ]);
    expect(read).not.toHaveBeenCalled();
  } finally {
    read.mockRestore();
  }
});

test("pack sections appear only where supported", async () => {
  const old = await pack("1.18.2");
  const filters = await pack("1.19");
  const flags = await pack("1.19.3");
  const overlays = await pack("1.20.2");
  expect(old("{|}").labels).toEqual(["pack"]);
  expect(old('{"pack":{|}}').labels).toEqual(["description", "pack_format"]);
  expect(filters("{|}").labels).toEqual(["pack", "filter"]);
  expect(filters('{"filter":{"block":[{"path":"test",|}]}}').labels).toEqual(["namespace"]);
  expect(flags("{|}").labels).toContain("features");
  expect(flags("{|}").labels).not.toContain("overlays");
  expect(overlays("{|}").labels).toContain("overlays");
  expect(overlays('{"pack":{"supported_formats":{|}}}').labels).toEqual([
    "min_inclusive",
    "max_inclusive",
  ]);
  expect(overlays('{"overlays":{"entries":[{"directory":"v2",|}]}}').labels).toEqual(["formats"]);
  expect(overlays('{"overlays":{"entries":[{"formats":{"max_inclusive":18,|}}]}}').labels).toEqual([
    "min_inclusive",
  ]);
});

test("modern metadata uses the exact minimum and the major maximum from built-in packs", async () => {
  const data = await pack("1.21.11");
  const resource = await pack("26.3", "resourcepacks");
  const modern = await pack("26.4.1");
  expect(data('{"pack":{"min_format":|}}').text).toBe('{"pack":{"min_format":[94, 1]}}');
  expect(data('{"pack":{"max_format":9|}}').text).toBe('{"pack":{"max_format":94}}');
  expect(data('{"pack":{"min_format":[94, |]}}').labels).toEqual(["1"]);
  expect(data('{"pack":{"max_format":[94, |]}}').labels).toEqual(["1"]);
  expect(data('{"pack":{"min_format":[87, |]}}').labels).toEqual([]);
  expect(data('{"pack":{"min_format":[94, 1, |]}}').labels).toEqual([]);
  expect(data('{"pack":{"min_format":[94, 1],|}}').labels).not.toContain("supported_formats");
  expect(resource('{"pack":{"min_format":|}}').labels).toEqual(["[97, 1]"]);
  expect(modern('{"overlays":{"entries":[{"min_format":|}]}}').labels).toEqual(["129"]);
  expect(modern('{"overlays":{"entries":[{|}]}}').labels).toEqual([
    "directory",
    "min_format",
    "max_format",
  ]);
});

test("legacy compatibility is decided separately for the pack and its overlay list", async () => {
  const data = await pack("1.21.9");
  const resource = await pack("1.21.9", "resourcepacks");
  expect(data('{"pack":{"min_format":81,|}}').labels).toContain("supported_formats");
  expect(data('{"pack":{"min_format":[82,0],|}}').labels).not.toContain("supported_formats");
  expect(resource('{"pack":{"min_format":[64,0],|}}').labels).toContain("supported_formats");
  expect(resource('{"pack":{"min_format":65,|}}').labels).not.toContain("supported_formats");
  expect(data('{"pack":{"min_format":61},"overlays":{"entries":[{|}]}}').labels).not.toContain(
    "formats",
  );
  expect(
    data('{"overlays":{"entries":[{"min_format":[81,0]},{"min_format":88,|}]}}').labels,
  ).toContain("formats");
});

test("experimental flags come from the selected version and skip existing entries", async () => {
  const first = await pack("1.19.3");
  const recent = await pack("1.21.4");
  const resource = await pack("1.21.4", "resourcepacks");
  expect(first('{"features":{"enabled":["bu|"]}}').text).toBe(
    '{"features":{"enabled":["minecraft:bundle"]}}',
  );
  expect(recent('{"features":{"enabled":["bu|"]}}').labels).toEqual([]);
  expect(
    recent('{"features":{"enabled":["minecart_improvements","minecraft:re|"]}}').labels,
  ).toEqual(["minecraft:redstone_experiments"]);
  expect(recent('{"features":{"enabled":["minecraft:trade_rebalance",|]}}').labels).not.toContain(
    "minecraft:trade_rebalance",
  );
  expect(resource("{|}").labels).not.toContain("features");
  expect(resource('{"language":{"en_us":{"region":"Test",|}}}').labels).toEqual([
    "name",
    "bidirectional",
  ]);
  expect(resource('{"language":{"en_us":{"bidirectional":f|}}}').labels).toEqual(["false"]);
});

test("ambiguous paths and unrecognized releases never guess a pack number", async () => {
  for (const [path, version] of [
    ["pack.mcmeta", "1.21.4"],
    ["unrelatedpacks/demo/pack.mcmeta", "1.21.4"],
    ["world/datapacks/demo/pack.mcmeta", "26.99"],
    ["world/datapacks/demo/pack.mcmeta", "constructor"],
  ] as const) {
    const provider = await loadProvider("JSON", path, version);
    expect(complete(provider, '{"pack":{"pack_format":|}}', true).labels).toEqual([]);
    expect(complete(provider, '{"pack":{"des|"}}').labels).toEqual(["description"]);
  }
  const provider = await loadProvider("JSON", "world\\DataPacks\\demo\\PACK.MCMETA", "1.21.4");
  expect(complete(provider, '{"pack":{"pack_format":|}}', true).labels).toEqual(["61"]);
});
