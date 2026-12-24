import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import { componentKeys, enchantmentKeys } from "#lib/minecraft/component-keys.ts";
import { componentChoices } from "#lib/minecraft/item-components.ts";
import { type JsonValue, propertyName, stringProperty } from "./json-context.ts";
import { boolean, type DataPack, strings } from "./pack-values.ts";
import { select } from "./source.ts";

function stackItem(state: EditorState, node: SyntaxNode) {
  for (let current: SyntaxNode | null = node; current; current = current.parent) {
    if (
      current.name === "Property" &&
      current.parent &&
      propertyName(state, current) === "components"
    )
      return stringProperty(state, current.parent, "id") ?? "";
  }
  return "";
}

function componentPath(pack: DataPack, fields: string[]) {
  const name = fields[0]?.replace(/^minecraft:/, "");
  if (!name || name === "custom_data" || !pack.registry("data_component_type").includes(name))
    return;
  return [name, ...fields.slice(1)].join(".").replaceAll(".[]", "[]");
}

export function componentFields(
  pack: DataPack,
  state: EditorState,
  object: SyntaxNode,
  fields: string[],
) {
  if (!fields.length) return { format: "id" as const, names: pack.registry("data_component_type") };
  const path = componentPath(pack, fields);
  if (!path) return;
  const keys = componentKeys(pack, stackItem(state, object), path);
  if (enchantmentKeys(pack, path) || path.endsWith(".components"))
    return { format: "id" as const, names: keys.filter((id) => !id.startsWith("#")) };
  return keys;
}

export function componentValue(
  pack: DataPack,
  state: EditorState,
  value: JsonValue,
  fields: string[],
) {
  const path = componentPath(pack, fields);
  if (!path) return null;
  const choices = componentChoices(pack, stackItem(state, value.container), path);
  if (choices === "boolean") return boolean(value);
  if (choices === "compound" || choices === "list") return null;
  if ("registry" in choices) return pack.names(value, choices.registry, choices.form);
  if (choices instanceof Map) {
    return select(
      value.from,
      value.to,
      value.prefix,
      Array.from(choices, ([label, swatch]) => ({
        label,
        swatch,
        type: "enum",
        apply: JSON.stringify(label),
      })),
    );
  }
  return strings(value, choices);
}
