import { inventoryComponents } from "#lib/minecraft/slots.ts";
import { stringProperty } from "./json-context.ts";
import {
  enumeration,
  type Fields,
  flag,
  id,
  ids,
  keyed,
  type Shape,
  scalar,
} from "./pack-schema.ts";
import { type DataPack, strings } from "./pack-values.ts";
import { lootEntity, type predicates } from "./predicates.ts";

const containers = enumeration(...inventoryComponents.map((key) => `minecraft:${key}`));

const copiedStates: Shape = {
  complete(pack, value, state) {
    const object = value.container.parent?.parent;
    const block = object && stringProperty(state, object, "block");
    const states = block && pack.blockProperties(block);
    return states ? strings(value, Object.keys(states)) : null;
  },
};

function bonusParameters(): Shape {
  return {
    fields(state, node) {
      const parent = node.parent?.parent;
      const formula = parent && stringProperty(state, parent, "formula");
      const fields: Fields = {};
      if (formula === "uniform_bonus_count") fields.bonusMultiplier = scalar;
      if (formula === "binomial_with_bonus_count") {
        fields.extra = scalar;
        fields.probability = scalar;
      }
      return fields;
    },
  };
}

export function lootFunctions(
  pack: DataPack,
  values: ReturnType<typeof predicates>,
  entries: Shape,
  conditions: Fields,
) {
  const { item, integer, decimal } = values;
  const modern = pack.supports("26.3");
  const components = pack.supports("1.20.5");
  const enchantments = pack.supports("1.21");
  const field = modern ? "type" : "function";
  const type = id("loot_function_type");
  const modifier: Shape = modern ? id("item_modifier") : {};
  const group: Shape = modern
    ? { ...id("item_modifier", "mixed"), items: modifier }
    : { items: modifier };
  const entity = lootEntity(pack);
  const componentIds: Shape = { items: id("data_component_type") };
  const add = pack.supports("1.17") ? flag : undefined;
  const replacing = pack.supports("1.21.11");
  const branch: Shape = modern ? group : { items: modifier };
  const tradeCost = pack.supports("26.1") ? flag : undefined;
  const variableCount = { count: decimal, limit: scalar };
  const handlers: Record<string, Fields> = {
    apply_bonus: {
      enchantment: id("enchantment"),
      formula: enumeration(
        "minecraft:ore_drops",
        "minecraft:uniform_bonus_count",
        "minecraft:binomial_with_bonus_count",
      ),
      parameters: bonusParameters(),
    },
    copy_components: {
      source: enumeration("block_entity"),
      include: componentIds,
      exclude: componentIds,
    },
    copy_name: { source: scalar },
    copy_nbt: {
      source: scalar,
      ops: {
        items: {
          fields: { source: scalar, target: scalar, op: enumeration("replace", "append", "merge") },
        },
      },
    },
    copy_state: { block: id("block"), properties: { items: copiedStates } },
    enchant_randomly: enchantments
      ? {
          options: ids("enchantment"),
          only_compatible: flag,
          include_additional_cost_component: tradeCost,
        }
      : { enchantments: { items: id("enchantment") } },
    enchant_with_levels: {
      levels: integer,
      include_additional_cost_component: tradeCost,
      ...(enchantments ? { options: ids("enchantment") } : { treasure: flag }),
    },
    enchanted_count_increase: { ...variableCount, enchantment: id("enchantment") },
    exploration_map: {
      destination: modern
        ? ids("worldgen/structure")
        : pack.supports("1.19")
          ? id("worldgen/structure", "bareTag")
          : scalar,
      decoration: components ? id("map_decoration_type") : scalar,
      zoom: scalar,
      search_radius: scalar,
      skip_existing_chunks: flag,
    },
    fill_player_head: { entity },
    filtered: {
      item_filter: item,
      ...(replacing ? { on_pass: branch, on_fail: branch } : { modifier }),
    },
    limit_count: { limit: { fields: { min: integer, max: integer } } },
    looting_enchant: variableCount,
    modify_contents: { component: containers, modifier: modern ? group : modifier },
    reference: { name: id("item_modifier") },
    sequence: { functions: group },
    set_attributes: {
      modifiers: {
        items: {
          fields: {
            attribute: id("attribute"),
            amount: decimal,
            id: scalar,
            operation: scalar,
            slot: scalar,
          },
        },
      },
      replace: components ? flag : undefined,
    },
    set_banner_pattern: {
      patterns: { items: { fields: { pattern: id("banner_pattern"), color: scalar } } },
      append: flag,
    },
    set_book_cover: { title: scalar, author: scalar, generation: scalar },
    set_components: { components: { components: true } },
    set_contents: {
      entries,
      ...(components
        ? { component: containers }
        : pack.supports("1.18")
          ? { type: id("block_entity_type") }
          : {}),
    },
    set_count: { count: integer, add },
    set_custom_data: { tag: scalar },
    set_damage: { damage: decimal, add },
    set_enchantments: { enchantments: keyed(pack.registry("enchantment"), integer), add: flag },
    set_instrument: { options: id("instrument", "tag") },
    set_item: { item: id("item") },
    set_loot_table: {
      [modern ? "loot_table_id" : "name"]: id("loot_table"),
      seed: scalar,
      type: !modern && pack.supports("1.18") ? id("block_entity_type") : undefined,
    },
    set_lore: { entity, lore: scalar, ...(components ? { mode: scalar } : { replace: flag }) },
    set_name: {
      name: {
        fields: {
          text: scalar,
          translate: scalar,
          with: scalar,
          extra: scalar,
          color: scalar,
          bold: flag,
          italic: flag,
          underlined: flag,
          strikethrough: flag,
          obfuscated: flag,
        },
      },
      entity,
      target: components ? enumeration("custom_name", "item_name") : undefined,
    },
    set_nbt: { tag: scalar },
    set_ominous_bottle_amplifier: { amplifier: integer },
    set_potion: { id: id("potion") },
    set_random_dyes: { number_of_dyes: integer },
    set_random_potion: { options: ids("potion") },
    set_stew_effect: {
      effects: { items: { fields: { type: id("mob_effect"), duration: integer } } },
    },
  };
  modifier.fields = (state, node) => {
    const kind = stringProperty(state, node, field);
    const base = { [field]: type, ...conditions };
    if (!kind || !pack.registry("loot_function_type").includes(kind)) return base;
    return { ...base, ...handlers[kind] };
  };
  branch.fields = modifier.fields;
  return { modifier, group };
}
