import type { CommandLine } from "./command-line.ts";
import type { Field } from "./fields.ts";
import type { Grammar } from "./grammar.ts";
import { itemFilterField } from "./item-predicate.ts";
import { inventoryComponents, itemSlots, slotFields, slotOrigins } from "./slots.ts";
import { currentTag, tagSpan } from "./snbt.ts";
import { resourceNames } from "./values.ts";

export function slotField(grammar: Grammar, line: CommandLine): Field | undefined {
  const tag = currentTag(line.prefix, 0, "source");
  if (!tag) return;
  const { path, token } = tag;
  const filter = /(?:^|[.])item_filter(?:[.](.*))?$/.exec(path);
  if (filter) return itemFilterField(grammar, line, { ...tag, path: filter[1] ?? "" });
  const field = path.split(".").at(-1);
  if (tag.key) {
    const keys = ["type", ...(slotFields.get(tag.type ?? "") ?? [])];
    return tagSpan(
      line,
      tag,
      keys.filter((key) => !tag.used?.has(key)),
    );
  }
  switch (field) {
    case "type":
      return tagSpan(line, tag, resourceNames(grammar.registry("slot_source_type"), token));
    case "slots":
      return tagSpan(line, tag, itemSlots(grammar, false));
    case "component":
      return tagSpan(line, tag, resourceNames(inventoryComponents, token));
    case "source":
      return tagSpan(line, tag, slotOrigins(grammar));
    case "slot_source":
    case "terms":
    case "terms[]":
      return tagSpan(
        line,
        tag,
        resourceNames(grammar.registry("slot_source"), token, field === "terms"),
      );
    case "limit":
      return tagSpan(line, tag, [], "<limit>");
    default:
      return undefined;
  }
}
