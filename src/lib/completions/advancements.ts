import { property, propertyName, rootObject, stringProperty } from "./json-context.ts";
import { enumeration, flag, id, packSource, type Shape, scalar } from "./pack-schema.ts";
import { type DataPack, strings } from "./pack-values.ts";
import { triggers } from "./triggers.ts";

const requirement: Shape = {
  complete: (_, value, state) => {
    const root = rootObject(state);
    const criteria = root && property(state, root, "criteria")?.getChild("Object");
    if (!criteria) return null;
    const used = new Set<string>();
    for (const entry of value.container.getChildren("String")) {
      if (entry.from !== value.from && entry.to - entry.from <= 258)
        used.add(state.sliceDoc(entry.from + 1, entry.to - 1));
    }
    const names = new Set<string>();
    for (const entry of criteria.getChildren("Property")) {
      const key = propertyName(state, entry);
      if (key && !used.has(key)) names.add(key);
    }
    return strings(value, [...names]);
  },
};

export function advancementSource(path: string, pack: DataPack) {
  const icon = pack.supports("1.20.5")
    ? { id: id("item"), count: scalar, components: { components: true } }
    : { item: id("item"), nbt: scalar };
  const choices = triggers(pack);
  const criterion: Shape = {
    fields: (state, node) => {
      const trigger = stringProperty(state, node, "trigger");
      const conditions =
        trigger && trigger !== "impossible" && pack.registry("trigger_type").includes(trigger)
          ? { fields: choices(trigger) }
          : undefined;
      return { trigger: id("trigger_type"), conditions };
    },
  };
  return packSource(path, pack, {
    fields: {
      parent: id("advancement"),
      display: {
        fields: {
          icon: { fields: icon },
          title: scalar,
          description: scalar,
          background: scalar,
          frame: enumeration("task", "goal", "challenge"),
          show_toast: flag,
          announce_to_chat: flag,
          hidden: flag,
        },
      },
      criteria: { entries: criterion },
      requirements: { items: { items: requirement } },
      rewards: {
        fields: {
          recipes: { items: id("recipe") },
          loot: { items: id("loot_table") },
          experience: scalar,
          function: id("function"),
        },
      },
      sends_telemetry_event: pack.supports("1.20") ? flag : undefined,
    },
  });
}
