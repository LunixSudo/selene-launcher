import { dyes } from "#lib/minecraft/colors.ts";
import type { DataShape } from "#lib/minecraft/data-shape.ts";
import { stringProperty } from "./json-context.ts";
import {
  enumeration,
  type Fields,
  flag,
  id,
  ids,
  keyed,
  range,
  type Shape,
  scalar,
} from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";
import { effectPredicates } from "./predicate-fields.ts";

const playerModes = ["survival", "creative", "adventure", "spectator"];
const distance = { fields: { absolute: range, horizontal: range, x: range, y: range, z: range } };

export function entityPredicate(pack: DataPack, item: DataShape, location: Shape): Shape {
  const entity: Shape = {};
  const kinds = pack.registry("entity_sub_predicate_type");
  const player = {
    looking_at: entity,
    gamemode: enumeration(...playerModes),
    level: range,
    recipes: { namespaced: true, fields: () => keyed(pack.registry("recipe"), flag).fields },
    advancements: {
      namespaced: true,
      fields: () => keyed(pack.registry("advancement"), flag).fields,
    },
    stats: scalar,
  };
  const subtypes: Record<string, Fields> = {
    player,
    lightning: { blocks_set_on_fire: range, entity_struck: entity },
    fishing_hook: { in_open_water: flag },
    raider: { is_captain: flag, has_raid: flag },
    sheep: { sheared: flag, color: enumeration(...dyes.keys()) },
    mooshroom: { variant: enumeration("red", "brown") },
    slime: { size: range },
    cube_mob: { size: range },
  };
  const subtype: Shape = {
    fields(state, node) {
      const type = stringProperty(state, node, "type");
      const fields: Fields = { type: id("entity_sub_predicate_type") };
      if (!type || !kinds.includes(type)) return fields;
      const registry = `${type}_variant`;
      if (pack.registry(registry).length) fields.variant = id(registry);
      return { ...fields, ...subtypes[type] };
    },
  };
  const equipment = {
    fields: {
      head: item,
      chest: item,
      legs: item,
      feet: item,
      mainhand: item,
      offhand: item,
      body: pack.supports("1.20.5") ? item : undefined,
      saddle: pack.supports("1.21.5") ? item : undefined,
    },
  };
  const flags = {
    fields: {
      is_on_fire: flag,
      is_sneaking: flag,
      is_sprinting: flag,
      is_swimming: flag,
      is_baby: flag,
      is_flying: pack.supports("1.21.2") ? flag : undefined,
    },
  };
  const common = {
    distance,
    effects: effectPredicates(pack),
    location,
    flags,
    nbt: scalar,
    equipment: pack.supports("1.14") ? equipment : undefined,
    vehicle: pack.supports("1.16") ? entity : undefined,
    passenger: pack.supports("1.17") ? entity : undefined,
    targeted_entity: pack.supports("1.16") ? entity : undefined,
    team: pack.supports("1.16") ? scalar : undefined,
    stepping_on: pack.supports("1.17") ? location : undefined,
    movement: pack.supports("1.21.2")
      ? { fields: { ...distance.fields, speed: range, vertical: range } }
      : undefined,
    components: pack.supports("1.21.5") ? { components: true } : undefined,
    predicates: pack.supports("1.21.5") ? item.fields?.predicates : undefined,
  };
  if (pack.supports("26.2")) {
    const fields: Fields = keyed(kinds, scalar).fields;
    for (const [type, fieldsForType] of Object.entries(subtypes)) {
      const key = `type_specific/${type}`;
      if (kinds.includes(key)) fields[key] = { fields: fieldsForType };
    }
    entity.namespaced = true;
    entity.fields = { ...fields, ...common, entity_type: ids("entity_type") };
  } else {
    entity.fields = {
      ...common,
      type: pack.supports("1.20.5") ? ids("entity_type") : id("entity_type", "mixed"),
      ...(pack.supports("1.19")
        ? { type_specific: subtype }
        : {
            catType: pack.supports("1.14") ? id("cat_texture") : undefined,
            player: pack.supports("1.14") ? { fields: player } : undefined,
            fishing_hook: pack.supports("1.16") ? { fields: subtypes.fishing_hook } : undefined,
            lightning_bolt: pack.supports("1.17") ? { fields: subtypes.lightning } : undefined,
          }),
    };
  }
  return entity;
}
