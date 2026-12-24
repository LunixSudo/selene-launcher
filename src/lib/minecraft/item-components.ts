import { dyes } from "./colors.ts";
import { componentKeys } from "./component-keys.ts";
import type { GameData } from "./registries.ts";

const resources = new Map([
  ["potion_contents", "potion"],
  ["potion_contents.potion", "potion"],
  ["potion_contents.custom_effects[].id", "mob_effect"],
  ["suspicious_stew_effects[].id", "mob_effect"],
  ["consumable.on_consume_effects[].effects[].id", "mob_effect"],
  ["death_protection.death_effects[].effects[].id", "mob_effect"],
  ["food.effects[].effect.id", "mob_effect"],
  ["consumable.on_consume_effects[].type", "consume_effect_type"],
  ["death_protection.death_effects[].type", "consume_effect_type"],
  ["trim.pattern", "trim_pattern"],
  ["trim.material", "trim_material"],
  ["banner_patterns[].pattern", "banner_pattern"],
  ["instrument", "instrument"],
  ["jukebox_playable", "jukebox_song"],
  ["jukebox_playable.song", "jukebox_song"],
  ["attribute_modifiers[].type", "attribute"],
  ["attribute_modifiers.modifiers[].type", "attribute"],
  ["recipes[]", "recipe"],
  ["tooltip_display.hidden_components[]", "data_component_type"],
  ["lodestone_tracker.target.dimension", "dimension"],
  ["block_entity_data.id", "block_entity_type"],
  ["entity_data.id", "entity_type"],
  ["container_loot.loot_table", "loot_table"],
  ["villager/variant", "villager_type"],
  ["damage_type", "damage_type"],
]);

const flags = new Set([
  "ambient",
  "show_icon",
  "show_in_tooltip",
  "show_particles",
  "enchantment_glint_override",
  "hide_tooltip",
  "has_trail",
  "has_twinkle",
  "dispensable",
  "tracked",
  "resolved",
  "custom_model_data.flags[]",
]);

export const attributeOperations = ["add_value", "add_multiplied_base", "add_multiplied_total"];
export const fireworkShapes = ["burst", "creeper", "large_ball", "small_ball", "star"];

export function attributeSlots(game: GameData) {
  return [
    "any",
    "armor",
    "body",
    "chest",
    "feet",
    "hand",
    "head",
    "legs",
    "mainhand",
    "offhand",
    ...(game.supports("1.21.5") ? ["saddle"] : []),
  ];
}

type ComponentChoices =
  | { registry: string; form?: "mixed" | "tag" }
  | "boolean"
  | "list"
  | "compound"
  | readonly string[]
  | Map<string, string>;

export function componentChoices(grammar: GameData, item: string, path: string): ComponentChoices {
  const shape = grammar.componentShape(path);
  const leaf = path.slice(path.lastIndexOf(".") + 1);
  if (shape?.boolean || flags.has(leaf) || flags.has(path)) return "boolean";
  if (path.startsWith("block_state.")) {
    const properties = grammar.blockProperties(item);
    return properties && Object.hasOwn(properties, leaf) ? (properties[leaf] ?? []) : [];
  }
  if (path.startsWith("attribute_modifiers")) {
    if (leaf === "operation") return attributeOperations;
    if (leaf === "slot") return attributeSlots(grammar);
  }
  if (path === "equippable.slot")
    return [
      "body",
      "chest",
      "feet",
      "head",
      "legs",
      "mainhand",
      "offhand",
      ...(grammar.supports("1.21.5") ? ["saddle"] : []),
    ];
  if (path === "rarity") return ["common", "uncommon", "rare", "epic"];
  if (leaf === "shape") return fireworkShapes;
  if (
    leaf === "color" ||
    path === "base_color" ||
    /\/(?:color|collar|base_color|pattern_color)$/.test(path)
  )
    return dyes;

  let registry = resources.get(path);
  if (!registry && /\/(?:variant|sound_variant)$/.test(path)) registry = path.replace("/", "_");
  if (path === "note_block_sound" || leaf === "sound" || leaf.endsWith("_sound"))
    registry = "sound_event";
  if (path === "damage_resistant.types" || path === "blocks_attacks.bypassed_by")
    return { registry: "damage_type", form: "tag" };
  if (leaf === "blocks" || leaf === "blocks[]") return { registry: "block", form: "mixed" };
  if (leaf === "allowed_entities" || leaf === "allowed_entities[]")
    return { registry: "entity_type", form: "mixed" };
  if (path === "repairable.items" || path === "repairable.items[]")
    return { registry: "item", form: "mixed" };
  if (path === "pot_decorations[]" && !grammar.supports("26.3")) return { registry: "item" };
  if (
    leaf === "id" &&
    /^(?:container|bundle_contents|charged_projectiles|use_remainder|food\.using_converts_to|pot_decorations)/.test(
      path,
    )
  )
    registry = "item";
  if (registry) return { registry };

  if (shape?.list) return "list";
  if (shape?.compound || componentKeys(grammar, item, path).length) return "compound";
  return [];
}
