import { textColors } from "./colors.ts";
import type { CommandLine } from "./command-line.ts";
import type { Grammar, Step } from "./grammar.ts";
import { itemSlots } from "./slots.ts";

export const modes = ["adventure", "creative", "spectator", "survival"];
const colors = [...textColors.keys()];
const axes = ["x", "xy", "xyz", "xz", "y", "yz", "z"];
const criteria = [
  "air",
  "armor",
  "deathCount",
  "dummy",
  "food",
  "health",
  "level",
  "playerKillCount",
  "totalKillCount",
  "trigger",
  "xp",
  ...colors.flatMap((color) => [`killedByTeam.${color}`, `teamkill.${color}`]),
];

const statistics = new Map([
  ["minecraft.broken", "item"],
  ["minecraft.crafted", "item"],
  ["minecraft.custom", "custom_stat"],
  ["minecraft.dropped", "item"],
  ["minecraft.killed", "entity_type"],
  ["minecraft.killed_by", "entity_type"],
  ["minecraft.mined", "block"],
  ["minecraft.picked_up", "item"],
  ["minecraft.used", "item"],
]);

function objectives(grammar: Grammar, prefix: string) {
  if (grammar.legacy) {
    if (!grammar.supports("1.8"))
      return ["deathCount", "dummy", "health", "playerKillCount", "totalKillCount"];
    return [...criteria, ...grammar.registry("achievement")];
  }
  const name = prefix.split(":", 1)[0] ?? "";
  const registry = statistics.get(name);
  if (!registry)
    return [...criteria, ...Array.from(statistics.keys(), (key) => `${key}:minecraft.`)];
  const namespace = `${name}:minecraft.`;
  return grammar
    .registry(registry)
    .filter((id) => !id.startsWith("#"))
    .map((id) => namespace + id);
}

const display = ["list", "sidebar", ...colors.map((color) => `sidebar.team.${color}`)];

function resourceKey(step: Step) {
  switch (step.registry ?? step.parser) {
    case "item_stack":
    case "item_predicate":
      return "item";
    case "block_state":
    case "block_predicate":
      return "block";
    case "item_enchantment":
      return "enchantment";
    case "entity_summon":
      return "entity_type";
    case "feature":
      return "worldgen/feature";
    case "loot_predicate":
      return "predicate";
    case "loot_modifier":
      return "item_modifier";
    case "particle":
      return "particle_type";
    case "resource_location":
      if (step.name === "sound") return "sound_event";
      if (step.name === "template") return "structure";
      if (step.name === "style") return "waypoint_style";
      if (step.name === "modifier") return "item_modifier";
      return step.name;
    default:
      return step.registry ?? step.parser;
  }
}

export function acceptsPlayers(step: Step) {
  switch (step.parser) {
    case "message":
    case "game_profile":
    case "score_holder":
    case "score_holders":
    case "entity":
    case "entities":
    case "player":
    case "players":
      return true;
    default:
      return false;
  }
}

export function selectors(grammar: Grammar, step: Step, players: readonly string[]) {
  if (!grammar.supports("1.4.2")) return players;
  const values = [...players, "@a"];
  const entities =
    step.parser !== "player" && step.parser !== "players" && step.parser !== "game_profile";
  if (entities && grammar.supports("1.8")) {
    values.push("@e");
    if (grammar.supports("1.21")) values.push("@n");
  }
  values.push("@p", "@r");
  if (grammar.supports("1.12")) values.push("@s");
  if (step.parser === "score_holders") values.push("*");
  return values;
}

export function argumentValues(
  grammar: Grammar,
  step: Step,
  command: string,
  { prefix, words }: CommandLine,
  players: readonly string[],
): readonly string[] {
  if (step.parser === "message" && !prefix.startsWith("@")) return [];
  if (acceptsPlayers(step)) return selectors(grammar, step, players);
  if (step.name === "criterion") return grammar.advancementCriteria(words.at(-1) ?? "");
  switch (step.parser) {
    case "team":
      return grammar.registry("team");
    case "objective": {
      const trigger =
        command === "trigger" ||
        (command === "scoreboard" && words.at(-3) === "players" && words.at(-2) === "enable");
      return grammar.registry(trigger ? "trigger" : "objective");
    }
    case "resource_location":
      if (words.at(-1) === "storage" && (step.name === "source" || step.name === "target"))
        return resourceNames(grammar.registry("storage"), prefix);
      if (
        step.name === "id" &&
        ((command === "execute" && words.at(-1) === "bossbar") ||
          (command === "bossbar" && words.at(-1) !== "add"))
      )
        return resourceNames(grammar.registry("bossbar"), prefix);
      break;
    case "quoted_string":
      if (command !== "datapack") return [];
      if (step.name === "existing") return grammar.packNames(true);
      if (step.name === "name" && (words.at(-1) === "enable" || words.at(-1) === "disable"))
        return grammar.packNames(words.at(-1) === "disable");
      return [];
    case "bool":
      return ["false", "true"];
    case "gamemode":
      return grammar.supports("1.8") ? modes : ["adventure", "creative", "survival"];
    case "swizzle":
      return axes;
    case "color":
    case "team_color":
      return [...colors, "reset"];
    case "entity_anchor":
      return ["eyes", "feet"];
    case "operation":
      return ["%=", "*=", "+=", "-=", "/=", "<", "=", ">", "><"];
    case "dimension":
      return resourceNames(grammar.registry("dimension"), prefix);
    case "heightmap":
      return ["motion_blocking", "motion_blocking_no_leaves", "ocean_floor", "world_surface"];
    case "objective_criteria":
      return objectives(grammar, prefix);
    case "scoreboard_slot":
      if (!grammar.supports("1.8")) return ["list", "sidebar", "belowName"];
      return [...display, grammar.supports("1.20.2") ? "below_name" : "belowName"];
    case "item_slot":
    case "item_slots":
      return itemSlots(grammar, step.parser === "item_slot");
    case "slot_source":
      return [
        ...itemSlots(grammar, false),
        ...resourceNames(grammar.registry("slot_source"), prefix),
      ];
    case "swing_animation":
      return ["none", "stab", "whack"];
    case "template_mirror":
      return ["front_back", "left_right", "none"];
    case "template_rotation":
      return ["180", "clockwise_90", "counterclockwise_90", "none"];
    case "block_pos":
    case "vec3":
    case "rotation":
    case "vec2":
    case "column_pos":
      return prefix === "~" || (prefix === "^" && !grammar.legacy) ? [prefix] : [];
    case "greedy_string":
      if (step.name === "command") return grammar.root.map((item) => item.name);
      if (step.name === "function")
        return resourceNames(grammar.registry("function"), prefix, true);
      break;
  }
  let key = resourceKey(step);
  if (!key) return [];
  if (key === "biome" && grammar.registry("worldgen/biome").length) key = "worldgen/biome";
  if (key === "worldgen/configured_structure_feature" && !grammar.registry(key).length)
    key = "worldgen/structure";
  const tags =
    key === "function" ||
    step.parser?.includes("_or_tag") ||
    step.parser === "block_predicate" ||
    step.parser === "item_predicate";
  const ids = grammar.registry(key);
  if (
    grammar.legacy &&
    (key === "achievement" ||
      key === "particle_type" ||
      (key === "entity_type" && !grammar.supports("1.11")))
  )
    return ids;
  if (key === "entity_type") return summonableEntities(grammar, prefix);
  return resourceNames(ids, prefix, !!tags);
}

export function summonableEntities(grammar: Grammar, prefix: string) {
  const ids = grammar
    .registry("entity_type")
    .filter((id) => id !== "player" && id !== "fishing_bobber");
  return resourceNames(ids, prefix);
}

export function resourceNames(ids: readonly string[], prefix: string, tags = false) {
  const partial = prefix.startsWith("#") ? prefix.slice(1) : prefix;
  const namespaced =
    partial.startsWith("minecraft:") ||
    (partial.length >= 2 &&
      "minecraft:".startsWith(partial) &&
      !ids.some((id) => id.startsWith(prefix)));
  const matches = !tags && ids[0]?.startsWith("#") ? ids.filter((id) => !id.startsWith("#")) : ids;
  if (!namespaced) return matches;
  return matches.map((id) => {
    if (id.includes(":")) return id;
    return id.startsWith("#") ? `#minecraft:${id.slice(1)}` : `minecraft:${id}`;
  });
}
