import type { CompletionContext } from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";

export function propertyName(state: EditorState, property: SyntaxNode) {
  const name = property.getChild("PropertyName");
  if (!name || name.to - name.from > 258) return;
  return state.sliceDoc(name.from + 1, name.to - 1);
}

export function property(state: EditorState, object: SyntaxNode, name: string) {
  for (let node = object.firstChild; node; node = node.nextSibling) {
    if (node.name === "Property" && propertyName(state, node) === name) return node;
  }
  return null;
}

export function stringProperty(state: EditorState, object: SyntaxNode, name: string) {
  const value = property(state, object, name)?.getChild("String");
  if (!value || value.to - value.from > 258) return;
  return state.sliceDoc(value.from + 1, value.to - 1).replace(/^minecraft:/, "");
}

export function rootObject(state: EditorState) {
  return syntaxTree(state).topNode.getChild("Object");
}

export function jsonPath(state: EditorState, node: SyntaxNode) {
  const keys: string[] = [];
  for (let part: SyntaxNode | null = node; part; part = part.parent) {
    if (keys.length > 32) return;
    if (part.name === "Array") keys.push("[]");
    if (part.name === "Property") {
      const key = propertyName(state, part);
      if (!key || key === "[]") return;
      keys.push(key);
    }
  }
  return keys.reverse();
}

export function jsonValue({ state, pos, explicit }: CompletionContext) {
  const at = syntaxTree(state).resolveInner(pos, -1);
  let container: SyntaxNode | null = at;
  while (container && container.name !== "Array" && container.name !== "Property") {
    if (container.name === "Object" || container.name === "PropertyName") return;
    container = container.parent;
  }
  if (!container) return;

  // A partially typed ID can still be an error node in the JSON grammar.
  const before = state.sliceDoc(Math.max(container.from, pos - 512), pos);
  const match = /([[:,])\s*("?)([#\w./:-]*)$/.exec(before);
  if (!match || (match[1] === ":") !== (container.name === "Property")) return;
  const quoted = !!match[2];
  const prefix = match[3] ?? "";
  if (!prefix && !quoted && !explicit) return;
  const from = pos - prefix.length - Number(quoted);
  if (at.name === "String" && at.from !== from) return;

  const after = state.sliceDoc(pos, Math.min(pos + 512, state.doc.length));
  const tail = /^[#\w./:-]*"?(?=\s*(?:[,}\]]|$))/.exec(after)?.[0];
  if (tail === undefined || (!quoted && tail.endsWith('"'))) return;
  const to = pos + tail.length;
  if (at.name === "String" && at.to !== to) return;
  const path = jsonPath(state, container);
  if (!path) return;
  return { path, container, prefix, quoted, from, to };
}

export type JsonValue = NonNullable<ReturnType<typeof jsonValue>>;
