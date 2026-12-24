import { dyes } from "./colors.ts";
import type { CommandLine } from "./command-line.ts";
import { componentTag } from "./component-values.ts";
import type { Field } from "./fields.ts";
import type { Grammar } from "./grammar.ts";
import { currentTag, tagSpan } from "./snbt.ts";
import { textTag } from "./text-component.ts";
import { resourceNames } from "./values.ts";

export type Value =
  | "number"
  | "string"
  | "boolean"
  | "components"
  | "text"
  | "dye"
  | { fields: Tags }
  | { entries: Value }
  | { registry: string; tags?: boolean }
  | { choices: readonly string[] };

export interface Tags {
  [name: string]: Value | undefined;
}

export const compound = (fields: Tags): Value => ({ fields });
export const list = (entries: Value): Value => ({ entries });

function properties(value: Value | undefined) {
  return typeof value === "object" && "fields" in value ? value.fields : undefined;
}

export function readMember(value: Value | undefined, name: string) {
  const key = name.replace(/\[\]$/, "");
  const fields = properties(value);
  if (!fields || !Object.hasOwn(fields, key)) return;
  const member = fields[key];
  if (key === name) return member;
  if (typeof member === "object" && "entries" in member) return member.entries;
  return undefined;
}

function possibleValues(grammar: Grammar, value: Value, token: string) {
  if (value === "dye") return dyes;
  if (value === "components" || value === "text") return ["{"];
  if (value === "boolean") return ["false", "true"];
  if (typeof value === "string") return [];
  if ("registry" in value)
    return resourceNames(grammar.registry(value.registry), token, value.tags);
  if ("choices" in value) return value.choices;
  if ("fields" in value) return ["{"];
  return ["["];
}

export function namesIn(grammar: Grammar, value: Value, token: string, used?: ReadonlySet<string>) {
  if (value === "components") {
    const keys = grammar.registry("data_component_type").filter((name) => !used?.has(name));
    return resourceNames(keys, token);
  }
  const fields = properties(value);
  if (!fields) return;
  return Object.keys(fields)
    .filter((key) => fields[key] && !used?.has(key))
    .sort();
}

export function nbtField(
  grammar: Grammar,
  line: CommandLine,
  start: number,
  root: Value,
): Field | undefined {
  const tag = currentTag(line.prefix, start, "root");
  if (!tag) return;
  const path = tag.path.split(".");
  let value: Value | undefined = root;
  for (let i = 1; i < path.length; i++) {
    if (value === "components") {
      const component = path
        .slice(i)
        .join(".")
        .replace(/^minecraft:/, "");
      return componentTag(grammar, line, tag.ownerId ?? "", { ...tag, path: component });
    }
    if (value === "text") return textTag(grammar, line, tag);
    value = readMember(value, path[i] ?? "");
    if (!value) return;
  }
  if (tag.key) {
    if (value === "text") return textTag(grammar, line, tag);
    const keys = namesIn(grammar, value, tag.token, tag.used);
    if (!keys) return;
    return tagSpan(line, tag, keys);
  }
  const name = path.at(-1)?.replace(/\[\]$/, "");
  const options = possibleValues(grammar, value, tag.token);
  if (
    !(options instanceof Map) &&
    (tag.quote || tag.token) &&
    (options[0] === "{" || options[0] === "[")
  )
    return;
  return tagSpan(line, tag, options, name && name !== "root" ? `<${name}>` : undefined);
}
