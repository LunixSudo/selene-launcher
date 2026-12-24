import type { SyntaxNode } from "@lezer/common";
import { local } from "#lib/local-servers.ts";
import { itemTables, releaseOrder } from "#lib/minecraft/registries.ts";
import { advancementSource } from "./advancements.ts";
import { jsonKeys } from "./json.ts";
import { jsonValue } from "./json-context.ts";
import { lootSource } from "./loot.ts";
import { boolean, DataPack, usedIdentifiers } from "./pack-values.ts";
import { recipeSource } from "./recipes.ts";
import type { Source } from "./source.ts";

const oldNames = new Map([
  ["items", "item"],
  ["blocks", "block"],
  ["entity_types", "entity_type"],
  ["fluids", "fluid"],
  ["game_events", "game_event"],
  ["functions", "function"],
  ["recipes", "recipe"],
  ["advancements", "advancement"],
  ["loot_tables", "loot_table"],
  ["predicates", "predicate"],
  ["item_modifiers", "item_modifier"],
]);

const firstRelease = new Map([
  ["recipe", "1.13"],
  ["advancement", "1.13"],
  ["loot_table", "1.13"],
  ["predicate", "1.15"],
  ["item_modifier", "1.17"],
  ["trade_set", "26.1"],
  ["villager_trade", "26.1"],
  ["slot_source", "26.3"],
  ["context_int_provider", "26.3"],
  ["context_float_provider", "26.3"],
]);

function dataResource(path: string, version?: string) {
  const match = /(?:^|\/)data\/([\w.-]+)\/(tags\/)?(worldgen\/\w+|\w+)\/([\w./-]+)\.json$/.exec(
    path,
  );
  if (!match) return;
  const [, namespace, tags, folder, name] = match;
  if (!folder || (version && releaseOrder.compare(version, "1.13") < 0)) return;
  const old = version && releaseOrder.compare(version, "1.21") < 0;
  if (old ? [...oldNames.values()].includes(folder) : oldNames.has(folder)) return;
  return {
    registry: oldNames.get(folder) ?? folder,
    tag: !!tags,
    id: `${tags ? "#" : ""}${namespace}:${name}`,
  };
}

function tagSource(path: string, pack: DataPack, registry: string): Source {
  const records = pack.supports("1.16.2");
  const keys = jsonKeys(path, { "": "replace values", "values.[]": records ? "id required" : "" });
  return (context) => {
    const value = jsonValue(context);
    if (!value) return keys(context);
    const { path: fields, container } = value;
    if (fields.length === 1 && fields[0] === "replace") return boolean(value);
    if (fields[0] !== "values" || fields[1] !== "[]") return null;
    let array: SyntaxNode | null = container;
    if (records && fields.length === 3) {
      if (fields[2] === "required") return boolean(value);
      if (fields[2] !== "id") return null;
      array = container.parent?.parent ?? null;
    } else if (fields.length !== 2) return null;
    if (array?.name !== "Array") return null;
    const used = usedIdentifiers(context.state, array, value.from);
    return pack.names(value, registry, "mixed", used);
  };
}

export async function jsonFile(path: string, version?: string, serverId?: string): Promise<Source> {
  if (path === "pack.mcmeta" || path.endsWith("/pack.mcmeta")) {
    const { packMetadata } = await import("./pack-metadata.ts");
    return packMetadata(path, version);
  }
  const file = dataResource(path, version);
  if (!file) return jsonKeys(path);
  const { registry, tag } = file;
  const first = firstRelease.get(registry);
  if ((!tag && !first) || (version && first && releaseOrder.compare(version, first) < 0))
    return jsonKeys(path);
  const [{ default: changes }, items, advancements] = await Promise.all([
    import("#lib/minecraft/data/registries.json"),
    tag ? undefined : itemTables(),
    !tag && registry === "advancement"
      ? import("#lib/minecraft/data/advancements.json")
      : undefined,
  ]);
  if (
    tag &&
    registry !== "function" &&
    registry !== "slot_source" &&
    !Object.hasOwn(changes, registry)
  )
    return jsonKeys(path);
  const resources = serverId ? local.resources(serverId) : undefined;
  const pack = new DataPack(
    version,
    { registries: changes, advancements: advancements?.default, ...items },
    resources,
    file,
  );
  if (tag) return tagSource(path, pack, registry);
  if (registry === "advancement") return advancementSource(path, pack);
  if (registry === "recipe") return recipeSource(path, pack);
  return lootSource(path, pack, registry);
}
