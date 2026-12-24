import { type DataShape, enumeration, flag, id, ids, keyed, range, scalar } from "./data-shape.ts";
import { attributeOperations, attributeSlots, fireworkShapes } from "./item-components.ts";
import type { GameData } from "./registries.ts";

export function matched(game: GameData, name: "item" | "block" | "fluid") {
  const multiple = game.supports("1.17");
  const field = multiple ? `${name}s` : name;
  if (game.supports("1.20.5")) return { [field]: ids(name) };
  return {
    [field]: multiple ? { items: id(name) } : id(name),
    tag: id(name, "bareTag"),
  };
}

export function effectPredicates(game: GameData) {
  return keyed(game.registry("mob_effect"), {
    fields: { amplifier: range, duration: range, ambient: flag, visible: flag },
  });
}

function collection(test: DataShape): DataShape {
  return {
    fields: {
      contains: { items: test },
      count: { items: { fields: { test, count: range } } },
      size: range,
    },
  };
}

function componentPredicates(game: GameData) {
  const registry = game.supports("1.21.5")
    ? "data_component_predicate_type"
    : "item_sub_predicate_type";
  return [...game.registry(registry), ...game.registry("loot_component_predicate")];
}

export function itemPredicate(game: GameData): DataShape {
  const enchantments: DataShape = {
    items: {
      fields: {
        ...(game.supports("1.21")
          ? { enchantments: ids("enchantment") }
          : { enchantment: id("enchantment") }),
        levels: range,
      },
    },
  };
  const basics = { ...matched(game, "item"), count: range };
  if (!game.supports("1.20.5")) {
    return {
      fields: {
        ...basics,
        enchantments,
        stored_enchantments: enchantments,
        durability: range,
        potion: id("potion"),
        nbt: scalar,
      },
    };
  }

  const predicates = keyed(componentPredicates(game), scalar);
  const item: DataShape = { fields: { ...basics, components: { components: true }, predicates } };
  const contents = { fields: { items: collection(item) } };
  const explosion = {
    fields: { shape: enumeration(...fireworkShapes), has_trail: flag, has_twinkle: flag },
  };
  const modifier = {
    fields: {
      attribute: ids("attribute"),
      id: scalar,
      amount: range,
      operation: enumeration(...attributeOperations),
      slot: enumeration(...attributeSlots(game)),
    },
  };
  const pages = collection(scalar);
  const shapes: Record<string, DataShape> = {
    enchantments,
    stored_enchantments: enchantments,
    damage: { fields: { durability: range, damage: range } },
    trim: { fields: { material: ids("trim_material"), pattern: ids("trim_pattern") } },
    potion_contents: game.supports("26.3")
      ? { fields: { potions: ids("potion"), effects: collection(effectPredicates(game)) } }
      : ids("potion"),
    container: contents,
    bundle_contents: contents,
    attribute_modifiers: { fields: { modifiers: collection(modifier) } },
    firework_explosion: explosion,
    fireworks: { fields: { flight_duration: range, explosions: collection(explosion) } },
    jukebox_playable: { fields: { song: ids("jukebox_song") } },
    "villager/variant": ids("villager_type"),
    writable_book_content: { fields: { pages } },
    written_book_content: {
      fields: { pages, generation: range, author: scalar, title: scalar, resolved: flag },
    },
  };
  for (const [name, shape] of Object.entries(shapes)) {
    if (Object.hasOwn(predicates.fields, name)) predicates.fields[name] = shape;
  }
  return item;
}
