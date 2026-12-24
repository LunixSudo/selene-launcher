import { type Fields, id, ids, range, scalar } from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";

import { blockStates, effectPredicates } from "./predicate-fields.ts";
import { predicates } from "./predicates.ts";

export function triggers(pack: DataPack) {
  const match = predicates(pack);
  const entity = match.target;
  const multiple = pack.supports("26.3");
  const block = multiple ? { blocks: ids("block") } : { block: id("block") };
  const crafted = multiple ? { recipes: ids("recipe") } : { recipe_id: id("recipe") };
  const common = pack.supports("1.16") ? { player: entity } : {};
  const location = multiple ? match.condition : { items: match.condition };
  const state = blockStates(pack, multiple ? "blocks" : "block");
  const usingBlock = pack.supports("1.20")
    ? { location }
    : { location: match.location, item: match.item };
  const distance = { fields: { absolute: range, horizontal: range, x: range, y: range, z: range } };
  const travel = { start_position: match.location, distance };
  const kill = { entity, killing_blow: match.source };
  const item = { item: match.item };
  const interaction = { entity, item: match.item };
  const targets = { victims: { items: entity }, unique_entity_types: range };
  const conditions: Record<string, Fields> = {
    allay_drop_item_on_block: usingBlock,
    any_block_use: { location },
    bee_nest_destroyed: {
      ...block,
      ...item,
      num_bees_inside: range,
      state: multiple ? state : undefined,
    },
    bred_animals: { parent: entity, partner: entity, child: entity },
    brewed_potion: { potion: multiple ? { fields: { potions: ids("potion") } } : id("potion") },
    changed_dimension: { from: id("dimension"), to: id("dimension") },
    channeled_lightning: { victims: { items: entity } },
    construct_beacon: { level: range },
    consume_item: item,
    crafter_recipe_crafted: { ...crafted, ingredients: { items: match.item } },
    cured_zombie_villager: { zombie: entity, villager: entity },
    default_block_use: { location },
    effects_changed: {
      effects: effectPredicates(pack),
      source: pack.supports("1.17") ? entity : undefined,
    },
    enchanted_item: { ...item, levels: range },
    enter_block: { ...block, state },
    entity_hurt_player: { damage: match.damage },
    entity_killed_player: kill,
    fall_after_explosion: { ...travel, cause: entity },
    fall_from_height: travel,
    filled_bucket: item,
    fishing_rod_hooked: { rod: match.item, ...interaction },
    inventory_changed: {
      items: { items: match.item },
      slots: { fields: { occupied: range, full: range, empty: range } },
    },
    item_durability_changed: { ...item, durability: range, delta: range },
    item_used_on_block: usingBlock,
    kill_mob_near_sculk_catalyst: kill,
    killed_by_arrow: { ...targets, fired_from_weapon: match.item },
    killed_by_crossbow: targets,
    levitation: { distance, duration: range },
    lightning_strike: { lightning: entity, bystander: entity },
    location: pack.supports("1.19")
      ? {}
      : pack.supports("1.16")
        ? { location: match.location }
        : { biome: id("biome"), feature: scalar, dimension: id("dimension") },
    nether_travel: pack.supports("1.17")
      ? travel
      : { entered: match.location, exited: match.location, distance },
    placed_block: pack.supports("1.20") ? { location } : { ...block, ...usingBlock, state },
    player_generates_container_loot: multiple
      ? { loot_tables: ids("loot_table") }
      : { loot_table: id("loot_table") },
    player_hurt_entity: { damage: match.damage, entity },
    player_interacted_with_entity: interaction,
    player_killed_entity: kill,
    player_sheared_equipment: interaction,
    recipe_crafted: { ...crafted, ingredients: { items: match.item } },
    recipe_unlocked: multiple ? { recipes: ids("recipe") } : { recipe: id("recipe") },
    ride_entity_in_lava: travel,
    safely_harvest_honey: { block: match.block, ...item },
    shot_crossbow: item,
    slide_down_block: { ...block, state },
    spear_mobs: { count: range },
    summoned_entity: { entity },
    tame_animal: { entity },
    target_hit: { signal_strength: range, projectile: entity },
    thrown_item_picked_up_by_entity: interaction,
    thrown_item_picked_up_by_player: interaction,
    used_ender_eye: { distance: range },
    used_totem: item,
    using_item: item,
    villager_trade: { villager: entity, ...item },
  };
  return (trigger: string): Fields => ({ ...common, ...conditions[trigger] });
}
