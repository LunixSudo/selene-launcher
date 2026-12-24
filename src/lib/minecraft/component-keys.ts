import type { GameData } from "./registries.ts";

const tooltip = new Set([
  "attribute_modifiers",
  "can_break",
  "can_place_on",
  "dyed_color",
  "enchantments",
  "jukebox_playable",
  "stored_enchantments",
  "trim",
  "unbreakable",
]);

const fields = new Map<string, readonly string[]>([
  ["potion_contents", ["potion", "custom_color", "custom_effects"]],
  ["fireworks", ["explosions", "flight_duration"]],
  ["firework_explosion", ["shape", "colors", "fade_colors", "has_trail", "has_twinkle"]],
  ["trim", ["material", "pattern"]],
  ["tooltip_display", ["hide_tooltip", "hidden_components"]],
  ["banner_patterns[]", ["pattern", "color"]],
  ["suspicious_stew_effects[]", ["id", "duration"]],
  ["container_loot", ["loot_table", "seed"]],
  ["lodestone_tracker", ["target", "tracked"]],
  ["lodestone_tracker.target", ["dimension", "pos"]],
  ["use_cooldown", ["seconds", "cooldown_group"]],
  ["use_remainder", ["id", "count", "components"]],
  ["container[]", ["slot", "item"]],
  ["container[].item", ["id", "count", "components"]],
  ["charged_projectiles[]", ["id", "count", "components"]],
  ["bundle_contents[]", ["id", "count", "components"]],
  ["entity_data", ["id"]],
  ["block_entity_data", ["id"]],
  ["tool", ["rules", "default_mining_speed", "damage_per_block"]],
  ["writable_book_content", ["pages"]],
  ["written_book_content", ["pages", "title", "author", "generation", "resolved"]],
  ["profile", ["name", "id", "properties"]],
  ["profile.properties[]", ["name", "value", "signature"]],
]);

const effects = new Set([
  "potion_contents.custom_effects[]",
  "food.effects[].effect",
  "consumable.on_consume_effects[].effects[]",
  "death_protection.death_effects[].effects[]",
]);

function extraFields(grammar: GameData, path: string) {
  if (effects.has(path))
    return ["id", "amplifier", "duration", "ambient", "show_particles", "show_icon"];
  switch (path) {
    case "potion_contents":
      return grammar.supports("1.21.2") ? ["custom_name"] : [];
    case "custom_model_data":
      return grammar.supports("1.21.4") ? ["colors", "flags", "floats", "strings"] : [];
    case "can_break":
    case "can_place_on":
      return grammar.supports("1.21.5") ? ["blocks", "state", "nbt"] : ["predicates"];
    case "can_break[]":
    case "can_place_on[]":
    case "can_break.predicates[]":
    case "can_place_on.predicates[]":
      return ["blocks", "state", "nbt"];
    case "dyed_color":
      return grammar.supports("1.21.5") ? [] : ["rgb"];
    case "fireworks.explosions[]":
      return fields.get("firework_explosion") ?? [];
    case "equippable":
      return ["dispensable"];
    default:
      return [];
  }
}

export function enchantmentKeys(grammar: GameData, path: string) {
  return grammar.supports("1.21.5")
    ? path === "enchantments" || path === "stored_enchantments"
    : path === "enchantments.levels" || path === "stored_enchantments.levels";
}

export function componentKeys(grammar: GameData, item: string, path: string) {
  if (path === "block_state") return Object.keys(grammar.blockProperties(item) ?? {});
  if (enchantmentKeys(grammar, path)) return grammar.registry("enchantment");
  if (path.endsWith(".components")) return grammar.registry("data_component_type");
  const keys = new Set(grammar.componentShape(path)?.fields);
  for (const key of fields.get(path) ?? []) keys.add(key);
  for (const key of extraFields(grammar, path)) keys.add(key);
  if (!grammar.supports("1.21.5") && tooltip.has(path)) keys.add("show_in_tooltip");
  return Array.from(keys).sort();
}
