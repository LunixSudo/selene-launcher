import type { CommandLine } from "./command-line.ts";
import { componentValue } from "./component-values.ts";
import { blockTags, entityTags } from "./entity-tags.ts";
import type { Grammar, Step } from "./grammar.ts";
import { predicateNames, predicateValue } from "./item-predicate.ts";
import { itemTags } from "./item-tags.ts";
import { dataTarget, dataValue, pathField } from "./nbt-path.ts";
import { nbtField } from "./nbt-schema.ts";
import { particleField } from "./particles.ts";
import { slotField } from "./slot-field.ts";
import { currentTag, tagSpan } from "./snbt.ts";
import { textComponent } from "./text-component.ts";
import { acceptsPlayers, modes, resourceNames } from "./values.ts";

export interface Field {
  from: number;
  to: number;
  prefix: string;
  values: readonly string[];
  palette?: ReadonlyMap<string, string>;
  usage?: string;
}

const keys = [
  "advancements",
  "distance",
  "dx",
  "dy",
  "dz",
  "gamemode",
  "level",
  "limit",
  "name",
  "nbt",
  "predicate",
  "scores",
  "sort",
  "tag",
  "team",
  "type",
  "x",
  "x_rotation",
  "y",
  "y_rotation",
  "z",
];

function legacyKeys(grammar: Grammar) {
  const keys = ["c", "l", "lm", "m", "name", "r", "rm", "x", "y", "z"];
  if (grammar.supports("1.5")) keys.push("team");
  if (grammar.supports("1.8")) keys.push("dx", "dy", "dz", "rx", "rxm", "ry", "rym", "type");
  if (grammar.supports("1.9")) keys.push("tag");
  return keys.sort();
}

function selectorValues(grammar: Grammar, key: string, prefix: string, players: readonly string[]) {
  switch (key) {
    case "type":
      if (!grammar.supports("1.11")) return grammar.registry("entity_type");
      return resourceNames(grammar.registry("entity_type"), prefix, true);
    case "m":
      return grammar.supports("1.11") ? modes : [];
    case "gamemode":
      return modes;
    case "sort":
      return ["arbitrary", "furthest", "nearest", "random"];
    case "name":
      return players;
    case "team":
      return grammar.registry("team");
    case "predicate":
      return grammar.supports("1.15") ? resourceNames(grammar.registry("predicate"), prefix) : [];
    default:
      return [];
  }
}

interface Members {
  used: Map<string, string>;
  start: number;
  nested: boolean;
}

// A comma only separates fields at the current depth, outside quoted values.
function members(text: string, from: number, alternatives = false): Members | undefined {
  const used = new Map<string, string>();
  let start = from;
  let quote = "";
  let depth = 0;
  for (let i = from; i < text.length; i++) {
    const char = text[i];
    if (quote) {
      if (char === "\\") i++;
      else if (char === quote) quote = "";
    } else if (char === '"' || char === "'") {
      quote = char;
    } else if (char === "[" || char === "{" || char === "(") {
      depth++;
    } else if (char === "]" || char === "}" || char === ")") {
      if (!depth) return;
      depth--;
    } else if (depth === 0 && (char === "," || (alternatives && char === "|"))) {
      const field = text.slice(start, i).trim();
      const key = /^[!]?((?:minecraft:)?[\w.:/-]+)/.exec(field);
      if (key?.[1]) {
        const name = key[1].replace(/^minecraft:/, "");
        used.set(name, field.slice(key[0].length).replace(/^\s*=\s*/, ""));
      }
      start = i + 1;
    }
  }
  while (text[start] === " " || text[start] === "\t") start++;
  return { used, start, nested: !!quote || depth > 0 };
}

function tail({ current, prefix }: CommandLine, offset: number) {
  const rest = current.text.slice(prefix.length);
  const end = /^[\w.:\-/#]*/.exec(rest)?.[0].length ?? 0;
  return {
    from: current.start + offset,
    to: current.start + prefix.length + end,
    prefix: prefix.slice(offset),
  };
}

function keysAt(
  line: CommandLine,
  start: number,
  labels: readonly string[],
  usage?: string,
): Field {
  const span = tail(line, start);
  const suffix = line.current.text.slice(span.to - line.current.start);
  if (suffix.startsWith("=")) span.to++;
  const delimiter = /^\s+=/.test(suffix) ? "" : "=";
  return { ...span, values: labels.map((name) => name + delimiter), usage };
}

function criteriaAt(grammar: Grammar, line: CommandLine, id: string, from: number) {
  const list = members(line.prefix, from + 1);
  if (!list || list.nested) return;
  const { start, used } = list;
  const pair = /^[\w.:/-]+\s*=\s*/.exec(line.prefix.slice(start));
  if (pair) return { ...tail(line, start + pair[0].length), values: ["false", "true"] };
  const names = grammar
    .advancementCriteria(id)
    .filter((name) => !used.has(name.replace(/^minecraft:/, "")));
  return keysAt(line, start, names, "<criterion>");
}

function selectorMap(
  grammar: Grammar,
  line: CommandLine,
  key: string,
  from: number,
): Field | undefined {
  if (line.prefix[from] !== "{" || (key !== "advancements" && key !== "scores")) return;
  const list = members(line.prefix, from + 1);
  if (!list) return;
  const { start, used } = list;
  const value = /^([\w.:/-]+)\s*=\s*/.exec(line.prefix.slice(start));
  const scores = key === "scores";
  if (list.nested) {
    if (scores || !value?.[1]) return;
    const open = start + value[0].length;
    if (line.prefix[open] === "{") return criteriaAt(grammar, line, value[1], open);
    return;
  }
  if (value) {
    const span = tail(line, start + value[0].length);
    return scores
      ? { ...span, values: [], usage: "<range>" }
      : { ...span, values: ["false", "true"] };
  }
  if (scores) {
    const names = grammar.registry("objective").filter((name) => !used.has(name));
    return keysAt(line, start, names, "<objective>");
  }
  const names = grammar.registry("advancement").filter((name) => !used.has(name));
  return keysAt(line, start, resourceNames(names, line.prefix.slice(start)), "<advancement>");
}

function selector(
  grammar: Grammar,
  line: CommandLine,
  players: readonly string[],
  { start, used, nested }: Members,
): Field | undefined {
  const pair = /^([a-z_]+)\s*=\s*!?/.exec(line.prefix.slice(start));
  const key = pair?.[1];
  if (!pair || !key) {
    if (nested) return;
    const available = (grammar.legacy ? legacyKeys(grammar) : keys).filter((name) => {
      if (grammar.legacy) return !used.has(name);
      if (line.prefix[1] === "s" && (name === "limit" || name === "sort")) return false;
      if (name === "predicate" && !grammar.supports("1.15")) return false;
      if (!used.has(name) || ["nbt", "predicate", "tag"].includes(name)) return true;
      return ["type", "gamemode", "name"].includes(name) && used.get(name)?.startsWith("!");
    });
    return keysAt(line, start, available);
  }
  const from = start + pair[0].length;
  if (key === "nbt" && !grammar.legacy) {
    const type = used.get("type");
    const id = type && !/^[!#]/.test(type) ? type : undefined;
    return nbtField(grammar, line, from, entityTags(grammar, id));
  }
  if (nested) return selectorMap(grammar, line, key, from);
  const field = tail(line, from);
  return {
    ...field,
    values: selectorValues(grammar, key, field.prefix, players),
    usage: `<${key}>`,
  };
}

function blockField(
  grammar: Grammar,
  line: CommandLine,
  id: string,
  { start, used }: Members,
): Field | undefined {
  const properties = grammar.blockProperties(id);
  if (!properties) return;
  const pair = /^([\w]+)\s*=\s*/.exec(line.prefix.slice(start));
  const key = pair?.[1];
  if (!pair || !key)
    return keysAt(
      line,
      start,
      Object.keys(properties).filter((name) => !used.has(name)),
    );
  const values = Object.hasOwn(properties, key) && properties[key];
  if (!values) return;
  return { ...tail(line, start + pair[0].length), values, usage: `<${key}>` };
}

export function fieldAtCursor(
  grammar: Grammar,
  line: CommandLine,
  branch: readonly Step[],
  players: readonly string[],
  command: string,
): Field | undefined {
  const { prefix } = line;
  const first = branch[0];
  if (first?.parser === "nbt_path") return pathField(grammar, line);
  if (first?.parser === "nbt_tag") return dataValue(grammar, line);
  if (prefix[0] === "{" || prefix[0] === "[") {
    if (first?.parser === "slot_source") return slotField(grammar, line);
    if (
      command === "function" &&
      branch.some((step) => step.name === "arguments" && step.parser === "nbt_compound_tag")
    ) {
      const keys = grammar.functionParameters(line.words.at(-1) ?? "");
      if (!keys) return;
      const tag = currentTag(prefix, 0, "arguments");
      if (!tag) return;
      if (tag.key && tag.path === "arguments")
        return tagSpan(
          line,
          tag,
          keys.filter((name) => !tag.used?.has(name)),
        );
      const field = tag.path.slice("arguments.".length);
      if (!tag.key && keys.includes(field)) return tagSpan(line, tag, [], `<${field}>`);
      return;
    }
    const text = branch.find((step) => step.parser === "component" || step.parser === "style");
    if (text?.parser) return textComponent(grammar, line, 0, text.parser);
    if (
      grammar.legacy &&
      branch.some((step) => step.parser === "nbt") &&
      ["give", "clear", "replaceitem"].includes(command)
    ) {
      return nbtField(grammar, line, 0, itemTags(grammar, line.words.at(-3) ?? ""));
    }
    if (
      (first?.parser === "nbt" || first?.parser === "nbt_compound_tag") &&
      first.name !== "arguments"
    ) {
      const { words } = line;
      if (command === "summon")
        return nbtField(grammar, line, 0, entityTags(grammar, words.at(-4)));
      if (command === "entitydata" || command === "testfor")
        return nbtField(grammar, line, 0, entityTags(grammar));
      const target = command === "blockdata" ? blockTags(grammar) : dataTarget(grammar, words);
      if (target) return nbtField(grammar, line, 0, target);
    }
  }
  const brace = prefix.indexOf("{");
  if (brace > 0) {
    if (branch.some((step) => step.parser === "particle"))
      return particleField(grammar, line, brace);
    if (branch.some((step) => step.parser === "block_state" || step.parser === "block_predicate")) {
      const block = blockTags(grammar, prefix.slice(0, brace));
      if (block) return nbtField(grammar, line, brace, block);
    }
    if (
      !grammar.supports("1.20.5") &&
      branch.some((step) => step.parser === "item_stack" || step.parser === "item_predicate")
    ) {
      return nbtField(grammar, line, brace, itemTags(grammar, prefix.slice(0, brace)));
    }
  }
  const open = prefix.indexOf("[");
  if (open < 1) return;
  const predicate = branch.some((step) => step.parser === "item_predicate");
  const list = members(prefix, open + 1, predicate);
  if (!list) return;
  const id = prefix.slice(0, open);
  if (/^@[paresn]$/.test(id) && grammar.supports("1.4.2") && branch.some(acceptsPlayers))
    return selector(grammar, line, players, list);
  if (grammar.legacy) return;
  if (branch.some((step) => step.parser === "block_state" || step.parser === "block_predicate"))
    return list.nested ? undefined : blockField(grammar, line, id, list);
  if (
    (predicate || branch.some((step) => step.parser === "item_stack")) &&
    grammar.supports("1.20.5")
  ) {
    const { start, used, nested } = list;
    const remove = prefix[start] === "!";
    const offset = start + (remove ? 1 : 0);
    const pair = /^([\w.:/-]+)\s*([=~])\s*/.exec(prefix.slice(offset));
    if (pair?.[1]) {
      const from = offset + pair[0].length;
      if (pair[2] === "~")
        return predicate ? predicateValue(grammar, line, pair[1], from) : undefined;
      return componentValue(grammar, line, id, pair[1], from);
    }
    if (nested) return;
    const field = tail(line, offset);
    if (predicate) return predicateNames(grammar, field, line);
    const names = grammar.registry("data_component_type").filter((name) => !used.has(name));
    const values = resourceNames(names, field.prefix);
    if (!remove) return keysAt(line, offset, values, "<component>");
    return { ...field, values, usage: "<component>" };
  }
  return undefined;
}
