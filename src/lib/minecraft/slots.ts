import type { GameData } from "./registries.ts";

function slots(name: string, count: number) {
  return Array.from({ length: count }, (_, i) => `${name}.${i}`);
}

const equipment = [
  "armor.chest",
  "armor.feet",
  "armor.head",
  "armor.legs",
  "weapon",
  "weapon.mainhand",
  "weapon.offhand",
  "horse.chest",
  ...slots("container", 54),
  ...slots("enderchest", 27),
  ...slots("hotbar", 9),
  ...slots("inventory", 27),
  ...slots("horse", 15),
  ...slots("villager", 8),
];

const ranges = [
  "armor",
  "container",
  "enderchest",
  "horse",
  "hotbar",
  "inventory",
  "player.crafting",
  "villager",
  "weapon",
].map((name) => `${name}.*`);

export function itemSlots(grammar: GameData, single: boolean) {
  if (!grammar.supports("1.13")) {
    const slots = equipment.filter((key) => grammar.supports("1.9") || !key.startsWith("weapon."));
    return [...slots, "horse.armor", "horse.saddle"].map((key) => `slot.${key}`);
  }
  const modern = grammar.supports("1.20.5");
  const extra = modern
    ? ["armor.body", "player.cursor", ...slots("player.crafting", 4)]
    : ["horse.armor"];
  const saddle = grammar.supports("1.21.5") ? "saddle" : "horse.saddle";
  return [...equipment, ...extra, saddle, ...(modern && !single ? ranges : [])];
}

export const inventoryComponents = ["container", "bundle_contents", "charged_projectiles"];

export const slotFields = new Map([
  ["contents", ["component", "slot_source"]],
  ["filtered", ["item_filter", "slot_source"]],
  ["group", ["terms"]],
  ["limit_slots", ["limit", "slot_source"]],
  ["slot_range", ["source", "slots"]],
]);

export function slotOrigins(game: GameData) {
  const sources = [
    "block_entity",
    "this",
    "attacking_entity",
    "last_damage_player",
    "direct_attacker",
    "target_entity",
    "interacting_entity",
  ];
  if (game.supports("26.3")) sources.push("container");
  return sources;
}
