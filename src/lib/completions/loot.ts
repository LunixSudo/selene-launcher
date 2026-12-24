import { stringProperty } from "./json-context.ts";
import { lootFunctions } from "./loot-functions.ts";
import { type Fields, flag, id, ids, packSource, type Shape, scalar } from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";
import { predicates } from "./predicates.ts";
import { slotSource } from "./slot-source.ts";

export function lootSource(path: string, pack: DataPack, registry: string) {
  const modern = pack.supports("26.3");
  const values = predicates(pack);
  const { condition, integer, decimal } = values;
  if (registry === "trade_set") {
    return packSource(path, pack, {
      fields: {
        trades: ids("villager_trade"),
        amount: integer,
        allow_duplicates: flag,
        random_sequence: id("sequence"),
      },
    });
  }
  if (registry === "context_int_provider" || registry === "context_float_provider") {
    const number = registry === "context_int_provider" ? integer : decimal;
    return packSource(path, pack, { fields: number.fields });
  }
  const slots = slotSource(pack, values.item);
  if (registry === "slot_source") return packSource(path, pack, { fields: slots.fields });
  if (registry === "predicate") {
    return packSource(path, pack, {
      fields: condition.fields,
      items: modern ? undefined : condition,
    });
  }
  const conditions: Fields = modern ? { condition } : { conditions: { items: condition } };
  const entry: Shape = {};
  const entries = { items: entry };
  const { modifier, group } = lootFunctions(pack, values, entries, conditions);
  if (registry === "item_modifier") {
    return packSource(path, pack, {
      fields: modifier.fields,
      items: modern ? undefined : modifier,
    });
  }
  const modification = modern ? { modifier: group } : { functions: group };
  const table: Shape = {
    fields: {
      type: pack.supports("1.14") ? id(modern ? "context_key_set" : "loot_context") : undefined,
      random_sequence: pack.supports("1.20") ? id("sequence") : undefined,
      pools: {
        items: {
          fields: { rolls: integer, bonus_rolls: decimal, entries, ...conditions, ...modification },
        },
      },
      ...(pack.supports("1.14") ? modification : {}),
    },
  };
  const ref = id("loot_table");
  const inline = { ...ref, ...table };
  const value = modern ? { ...id("loot_table", "mixed"), ...table, items: inline } : inline;
  const type = id("loot_pool_entry_type");
  const payloads: Record<string, Fields> = {
    item: { name: id("item") },
    tag: { expand: flag, ...(modern ? { items: ids("item") } : { name: id("item", "bareTag") }) },
    loot_table: pack.supports("1.20.5") ? { value } : { name: ref },
    dynamic: { name: id("loot_dynamic") },
    slots: { slot_source: slots },
  };
  entry.fields = (state, node) => {
    const kind = stringProperty(state, node, "type");
    const base = { type, ...conditions };
    if (!kind || !pack.registry("loot_pool_entry_type").includes(kind)) return base;
    if (kind === "group" || kind === "alternatives" || kind === "sequence") {
      return { ...base, children: entries, ...(modern ? modification : {}) };
    }
    return { ...base, weight: scalar, quality: scalar, ...modification, ...payloads[kind] };
  };
  if (registry === "villager_trade") {
    const count = { fields: integer.fields };
    const stack = { id: id("item"), components: { components: true } };
    const cost = { fields: { ...stack, count } };
    return packSource(path, pack, {
      fields: {
        wants: cost,
        additional_wants: cost,
        gives: { fields: { ...stack, count: scalar } },
        ...(modern
          ? { given_item_modifier: { fields: modifier.fields, items: { fields: modifier.fields } } }
          : { given_item_modifiers: group }),
        max_uses: count,
        xp: count,
        reputation_discount: { fields: decimal.fields },
        merchant_predicate: condition,
        double_trade_price_enchantments: ids("enchantment"),
      },
    });
  }
  return packSource(path, pack, table);
}
