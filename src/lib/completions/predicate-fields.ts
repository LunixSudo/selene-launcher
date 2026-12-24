import { matched } from "#lib/minecraft/item-filter.ts";
import { property, stringProperty } from "./json-context.ts";
import { enumeration, flag, id, ids, range, type Shape, scalar } from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";

export { effectPredicates, itemPredicate } from "#lib/minecraft/item-filter.ts";

export function blockStates(pack: DataPack, key: string): Shape {
  return {
    fields(state, node) {
      const parent = node.parent?.parent;
      if (!parent) return {};
      const name = stringProperty(state, parent, key);
      const names = name ? [name] : [];
      if (!name) {
        const array = property(state, parent, key)?.getChild("Array");
        let left = 512;
        for (
          let node = array?.firstChild;
          node && left-- > 0 && names.length < 128;
          node = node.nextSibling
        ) {
          if (node.name === "String" && node.to - node.from <= 258)
            names.push(state.sliceDoc(node.from + 1, node.to - 1));
        }
      }
      const states = new Map<string, Set<string>>();
      for (const name of names) {
        const properties = pack.blockProperties(name);
        if (!properties) continue;
        for (const [field, values] of Object.entries(properties)) {
          if (!values) continue;
          const choices = states.get(field) ?? new Set<string>();
          for (const value of values) choices.add(value);
          states.set(field, choices);
        }
      }
      return Object.fromEntries([...states].map(([key, values]) => [key, enumeration(...values)]));
    },
  };
}

export function blockPredicate(pack: DataPack): Shape {
  return {
    fields: {
      ...matched(pack, "block"),
      state: blockStates(pack, pack.supports("1.17") ? "blocks" : "block"),
      nbt: scalar,
      components: pack.supports("1.21.5") ? { components: true } : undefined,
    },
  };
}

export function locationPredicate(pack: DataPack, block: Shape): Shape {
  const biome = pack.supports("1.18") ? "worldgen/biome" : "biome";
  const multiple = pack.supports("1.20.5");
  const structure = pack.supports("1.19")
    ? "worldgen/structure"
    : "worldgen/configured_structure_feature";
  const feature = pack.supports("1.18.2") ? id(structure) : scalar;
  return {
    fields: {
      dimension: id("dimension"),
      position: { fields: { x: range, y: range, z: range } },
      ...(multiple
        ? { biomes: ids(biome), structures: ids(structure) }
        : {
            biome: id(biome),
            ...(pack.supports("1.19") ? { structure: feature } : { feature }),
          }),
      smokey: pack.supports("1.15") ? flag : undefined,
      light: pack.supports("1.15") ? { fields: { light: range } } : undefined,
      block: pack.supports("1.15") ? block : undefined,
      fluid: pack.supports("1.15")
        ? { fields: { ...matched(pack, "fluid"), state: scalar } }
        : undefined,
      can_see_sky: pack.supports("1.21") ? flag : undefined,
    },
  };
}
