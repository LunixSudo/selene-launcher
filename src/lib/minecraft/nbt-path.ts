import type { CommandLine } from "./command-line.ts";
import { componentKeys, enchantmentKeys } from "./component-keys.ts";
import { componentTag } from "./component-values.ts";
import { blockTags, entityTags } from "./entity-tags.ts";
import type { Field } from "./fields.ts";
import type { Grammar } from "./grammar.ts";
import { namesIn, nbtField, readMember, type Value } from "./nbt-schema.ts";
import { currentTag } from "./snbt.ts";
import { resourceNames } from "./values.ts";

export function dataTarget(grammar: Grammar, words: readonly string[], end = words.length) {
  if (words[end - 2] === "entity") return entityTags(grammar);
  if (words[end - 4] === "block") return blockTags(grammar);
  return undefined;
}

type Target = Value | { component: string };

function child(target: Target, part: string) {
  const key = /^(?:"([^"\\]+)"|'([^'\\]+)'|([\w:-]+))(\[(?:-?\d+)?\])?$/.exec(part);
  const name = key?.[1] ?? key?.[2] ?? key?.[3];
  if (!name) return;
  const field = key?.[4] ? `${name}[]` : name;
  if (target === "components") return { component: field.replace(/^minecraft:/, "") };
  if (typeof target === "object" && "component" in target) {
    return { component: `${target.component}.${field}` };
  }
  return readMember(target, field);
}

// Keep dots inside quoted keys and SNBT filters in the same path segment.
function walk(target: Target, text: string, complete: boolean) {
  let start = 0,
    depth = 0,
    filter = -1,
    fields = 0;
  let quote = "";
  let field = "";
  for (let i = 0; i < text.length; i++) {
    const char = text[i];
    if (quote) {
      if (char === "\\") i++;
      else if (char === quote) quote = "";
      continue;
    }
    if (char === '"' || char === "'") quote = char;
    else if (char === "{") {
      if (depth === 0) {
        filter = i;
        field += text.slice(start, i);
      }
      if (++depth > 32) return;
    } else if (char === "}") {
      if (--depth < 0) return;
      if (depth === 0) start = i + 1;
    } else if (!depth && char === ".") {
      if (++fields > 32) return;
      const part = field + text.slice(start, i);
      if (part) {
        const next = child(target, part);
        if (!next) return;
        target = next;
      } else if (filter !== 0) return;
      start = i + 1;
      filter = -1;
      field = "";
    }
  }
  if (depth) {
    if (complete) return;
    const part = field.endsWith("[") ? `${field}]` : field;
    const next = part ? child(target, part) : target;
    if (next) return { target: next, start: filter, filter: true };
    return;
  }
  if (complete) {
    const next = child(target, field + text.slice(start));
    if (next) return { target: next, start, filter: false };
    return;
  }
  if (filter >= 0) return;
  return { target, start, filter: false };
}

function valueField(grammar: Grammar, line: CommandLine, from: number, target: Target) {
  if (typeof target === "object" && "component" in target) {
    const tag = currentTag(line.prefix, from, target.component);
    if (tag) return componentTag(grammar, line, "", tag);
    return;
  }
  return nbtField(grammar, line, from, target);
}

function names(grammar: Grammar, target: Target) {
  if (typeof target === "object" && "component" in target) {
    const keys = componentKeys(grammar, "", target.component);
    return enchantmentKeys(grammar, target.component) || target.component.endsWith(".components")
      ? resourceNames(keys, "minecraft:")
      : keys;
  }
  return namesIn(grammar, target, target === "components" ? "minecraft:" : "");
}

export function pathField(grammar: Grammar, line: CommandLine): Field | undefined {
  const { words, current, prefix } = line;
  const root = dataTarget(grammar, words);
  if (!root) return;
  const cursor = walk(root, prefix, false);
  if (!cursor) return;
  const { target, start, filter } = cursor;
  if (filter) return valueField(grammar, line, start, target);
  const name = prefix.slice(start);
  if (!/^["']?[\w:-]*$/.test(name)) return;
  const choices = names(grammar, target);
  if (!choices?.length) return;
  const quote = name[0] === "'" ? "'" : '"';
  const suffix = current.text.slice(prefix.length);
  const quoted = /^["']/.test(name) || (!name && /^["']/.test(suffix));
  const values = choices.map((key) => (quoted || key.includes(":") ? quote + key + quote : key));
  const end = /^(?:["'])?[\w:-]*["']?/.exec(suffix)?.[0] ?? "";
  return {
    from: current.start + start,
    to: current.start + prefix.length + end.length,
    prefix: name,
    values,
  };
}

export function dataValue(grammar: Grammar, line: CommandLine): Field | undefined {
  const { words } = line;
  if (words.at(-1) !== "value") return;
  const insert = words.at(-3) === "insert";
  const i = words.length - (insert ? 4 : 3);
  const target = dataTarget(grammar, words, i);
  const path = words[i];
  if (!target || !path) return;
  let value = walk(target, path, true)?.target;
  if (!value) return;
  if (insert || words.at(-2) === "append" || words.at(-2) === "prepend") {
    if (typeof value !== "object") return;
    if ("component" in value) value = { component: `${value.component}[]` };
    else if ("entries" in value) value = value.entries;
    else return;
  }
  return valueField(grammar, line, 0, value);
}
