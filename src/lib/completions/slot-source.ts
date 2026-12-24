import { inventoryComponents, itemSlots, slotFields, slotOrigins } from "#lib/minecraft/slots.ts";
import { stringProperty } from "./json-context.ts";
import { enumeration, type Fields, id, type Shape, scalar } from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";

export function slotSource(pack: DataPack, item: Shape): Shape {
  if (!pack.supports("1.21.11")) return {};
  const references = pack.supports("26.3");
  const source: Shape = references ? id("slot_source") : {};
  const terms: Shape = { items: source };
  const fields: Fields = {
    component: enumeration(...inventoryComponents.map((key) => `minecraft:${key}`)),
    item_filter: item,
    limit: scalar,
    slot_source: source,
    slots: enumeration(...itemSlots(pack, false)),
    source: enumeration(...slotOrigins(pack)),
    terms,
  };
  const type = id("slot_source_type");
  source.fields = (state, node) => {
    const kind = stringProperty(state, node, "type");
    const keys = kind && slotFields.get(kind);
    const allowed: Fields = { type };
    if (keys) for (const key of keys) allowed[key] = fields[key];
    return allowed;
  };
  if (references) Object.assign(terms, id("slot_source", "mixed"), { fields: source.fields });
  source.items = source;
  return source;
}
