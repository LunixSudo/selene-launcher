import type { CompletionResult } from "@codemirror/autocomplete";
import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import type { DataShape } from "#lib/minecraft/data-shape.ts";
import { componentFields, componentValue } from "./item-components.ts";
import { jsonKeys } from "./json.ts";
import { type JsonValue, jsonValue } from "./json-context.ts";
import { boolean, type DataPack, strings } from "./pack-values.ts";
import type { Source } from "./source.ts";

export { enumeration, flag, id, ids, keyed, range, scalar } from "#lib/minecraft/data-shape.ts";

export type Fields = Record<string, Shape | undefined>;
export interface Shape extends Omit<DataShape, "fields" | "items"> {
  fields?: Fields | ((state: EditorState, object: SyntaxNode) => Fields);
  entries?: Shape;
  items?: Shape;
  complete?: (pack: DataPack, value: JsonValue, state: EditorState) => CompletionResult | null;
}

function fieldsOf(shape: Shape, state: EditorState, node: SyntaxNode) {
  return typeof shape.fields === "function" ? shape.fields(state, node) : shape.fields;
}

function resolve(root: Shape, state: EditorState, node: SyntaxNode, path: string[]) {
  const ancestors = [];
  for (let part: SyntaxNode | null = node; part; part = part.parent) {
    if (part.name === "Object" || part.name === "Array") ancestors.push(part);
  }
  let shape: Shape | undefined = root;
  for (const [index, segment] of path.entries()) {
    const parent = ancestors.pop();
    if (!parent || !shape) return;
    if (shape.components) return { shape, components: path.slice(index) };
    if (segment === "[]") {
      shape = shape.items;
      continue;
    }
    const key = shape.namespaced ? segment.replace(/^minecraft:/, "") : segment;
    const fields = fieldsOf(shape, state, parent);
    shape = fields && Object.hasOwn(fields, key) ? fields[key] : shape.entries;
  }
  return shape ? { shape } : undefined;
}

export function packSource(path: string, pack: DataPack, root: Shape): Source {
  const keys = jsonKeys(path, (state, node, fields) => {
    const result = resolve(root, state, node, fields);
    if (!result) return;
    const { shape, components } = result;
    if (shape.components) return componentFields(pack, state, node, components ?? []);
    const allowed = fieldsOf(shape, state, node);
    if (!allowed) return;
    const names = Object.keys(allowed).filter((key) => allowed[key] !== undefined);
    return shape.namespaced ? { names, format: "id" } : names;
  });
  return (context) => {
    const value = jsonValue(context);
    if (!value) return keys(context);
    const result = resolve(root, context.state, value.container, value.path);
    if (!result) return null;
    const { shape, components } = result;
    if (shape.components) return componentValue(pack, context.state, value, components ?? []);
    if (shape.complete) return shape.complete(pack, value, context.state);
    const rule = shape.value;
    if (!rule) return null;
    if (rule === "boolean") return boolean(value);
    return "registry" in rule
      ? pack.names(value, rule.registry, rule.form)
      : strings(value, rule.choices);
  };
}
