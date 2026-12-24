import { entityPredicate } from "./entity-predicate.ts";
import { stringProperty } from "./json-context.ts";
import { levelValue, numberProviders } from "./loot-numbers.ts";
import {
  enumeration,
  type Fields,
  flag,
  id,
  ids,
  range,
  type Shape,
  scalar,
} from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";
import {
  blockPredicate,
  blockStates,
  itemPredicate,
  locationPredicate,
} from "./predicate-fields.ts";

export function lootEntity(pack: DataPack) {
  return pack.supports("1.21")
    ? enumeration("this", "attacker", "direct_attacker", "attacking_player")
    : enumeration("this", "killer", "direct_killer", "killer_player");
}

function damageSource(pack: DataPack, entity: Shape): Shape {
  const sources = { direct_entity: entity, source_entity: entity };
  return {
    fields: pack.supports("1.19.4")
      ? {
          ...sources,
          tags: {
            items: {
              fields: {
                id: pack.supports("26.3") ? ids("damage_type") : id("damage_type", "bareTag"),
                expected: flag,
              },
            },
          },
        }
      : {
          ...sources,
          is_projectile: flag,
          is_explosion: flag,
          bypasses_armor: flag,
          bypasses_invulnerability: flag,
          bypasses_magic: flag,
          is_fire: flag,
          is_magic: flag,
          is_lightning: flag,
        },
  };
}

export function predicates(pack: DataPack) {
  const item = itemPredicate(pack);
  const block = blockPredicate(pack);
  const location = locationPredicate(pack, block);
  const entity = entityPredicate(pack, item, location);
  const source = damageSource(pack, entity);
  const damage = {
    fields: { dealt: range, taken: range, blocked: flag, source_entity: entity, type: source },
  };
  const modern = pack.supports("26.3");
  const reference = id("predicate");
  const condition: Shape = modern ? { ...reference } : {};
  const terms: Shape = { items: condition };
  const who = lootEntity(pack);
  const { integer, decimal } = numberProviders(pack, condition, who);
  const comparison = modern ? integer : range;
  const checks: Record<string, Fields> = {
    alternative: { terms },
    all_of: { terms },
    any_of: { terms },
    inverted: { term: condition },
    reference: { name: reference },
    entity_properties: pack.supports("1.14")
      ? { entity: who, predicate: entity }
      : { entity: who, properties: { fields: { on_fire: flag } } },
    entity_scores: { entity: who, scores: { entries: comparison } },
    damage_source_properties: { predicate: source },
    block_state_property: { block: id("block"), properties: blockStates(pack, "block") },
    location_check: { offsetX: scalar, offsetY: scalar, offsetZ: scalar, predicate: location },
    match_tool: { predicate: item },
    random_chance: { chance: pack.supports("1.21") ? decimal : scalar },
    random_chance_with_looting: { chance: scalar, looting_multiplier: scalar },
    random_chance_with_enchanted_bonus: {
      unenchanted_chance: scalar,
      enchanted_chance: levelValue(pack),
      enchantment: id("enchantment"),
    },
    table_bonus: { enchantment: id("enchantment"), chances: scalar },
    weather_check: { raining: flag, thundering: flag },
    time_check: { period: scalar, value: comparison },
    value_check: { value: integer, range: { fields: { min: integer, max: integer } } },
    int_value_check: { value: integer, test: integer },
    float_value_check: { value: decimal, test: decimal },
    enchantment_active_check: { active: flag },
  };
  const field = modern ? "type" : "condition";
  const type = id("loot_condition_type");
  condition.fields = (state, node) => {
    const kind = stringProperty(state, node, field);
    const base = { [field]: type };
    if (!kind || !pack.registry("loot_condition_type").includes(kind)) return base;
    if (kind === "match_block") return { ...base, ...block.fields };
    return { ...base, ...checks[kind] };
  };
  if (modern) Object.assign(terms, id("predicate", "mixed"), { fields: condition.fields });
  const target = modern
    ? condition
    : pack.supports("1.16")
      ? { ...entity, items: condition }
      : entity;
  return { item, block, location, entity, source, damage, condition, target, integer, decimal };
}
