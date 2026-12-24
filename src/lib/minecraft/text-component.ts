import { textColors } from "./colors.ts";
import type { CommandLine } from "./command-line.ts";
import type { Grammar } from "./grammar.ts";
import { currentTag, type Tag, tagSpan } from "./snbt.ts";
import { resourceNames } from "./values.ts";

const formatting = ["bold", "italic", "obfuscated", "strikethrough", "underlined"];
const content = ["keybind", "score", "selector", "text", "translate"];
const clicks = ["change_page", "open_url", "run_command", "suggest_command"];
const hover = ["show_entity", "show_item", "show_text"];

function clickFields(action?: string) {
  switch (action) {
    case "change_page":
      return ["page"];
    case "open_url":
      return ["url"];
    case "run_command":
    case "suggest_command":
      return ["command"];
    case "copy_to_clipboard":
      return ["value"];
    case "show_dialog":
      return ["dialog"];
    case "custom":
      return ["id", "payload"];
    default:
      return ["action"];
  }
}

function hoverFields(action?: string) {
  switch (action) {
    case "show_text":
      return ["value"];
    case "show_item":
      return ["id", "count", "components"];
    case "show_entity":
      return ["id", "name", "uuid"];
    default:
      return ["action"];
  }
}

function keys(grammar: Grammar, { path, action, used }: Tag) {
  const modern = grammar.supports("1.21.5");
  const field = path.split(".").at(-1);
  switch (field) {
    case "clickEvent":
      return ["action", "value"];
    case "hoverEvent":
      return ["action", grammar.supports("1.16") ? "contents" : "value"];
    case "click_event":
      return clickFields(action);
    case "hover_event":
      return hoverFields(action);
    case "score":
      return ["name", "objective"];
    case "components":
      return grammar.registry("data_component_type");
  }
  const options = [
    ...formatting,
    "color",
    "insertion",
    modern ? "click_event" : "clickEvent",
    modern ? "hover_event" : "hoverEvent",
  ];
  if (grammar.supports("1.16")) options.push("font");
  if (grammar.supports("1.21.4")) options.push("shadow_color");
  if (path === "style") return options;
  options.push("extra");
  if (used?.has("translate")) {
    options.push("with");
    if (grammar.supports("1.19.4")) options.push("fallback");
  }
  if (used?.has("nbt")) {
    options.push("entity", "block", "interpret");
    if (grammar.supports("1.15")) options.push("storage");
  }
  if ((used?.has("nbt") || used?.has("selector")) && grammar.supports("1.17"))
    options.push("separator");
  if (grammar.supports("1.20.3")) options.push("type");
  if (used?.has("object")) {
    options.push("atlas", "sprite", "player", "hat");
  } else if (!used?.has("nbt") && !content.some((name) => used?.has(name))) {
    options.push(...content);
    if (grammar.supports("1.14")) options.push("nbt");
    if (grammar.supports("1.21.9")) options.push("object");
  }
  return options;
}

function values(grammar: Grammar, { path, action, token }: Tag) {
  const leaf = path.split(".").at(-1);
  switch (leaf) {
    case "action":
      if (/\.hover_?[Ee]vent\.action$/.test(path)) return hover;
      if (!/\.click_?[Ee]vent\.action$/.test(path)) return [];
      return [
        ...clicks,
        ...(grammar.supports("1.15") ? ["copy_to_clipboard"] : []),
        ...(grammar.supports("1.21.6") ? ["custom", "show_dialog"] : []),
      ];
    case "type":
      return [...content, "nbt", ...(grammar.supports("1.21.9") ? ["object"] : [])];
    case "object":
      return ["atlas", "player"];
    case "color":
      return textColors;
    case "objective":
      return grammar.registry("objective");
    case "dialog":
      return resourceNames(grammar.registry("dialog"), token);
    case "id":
      if (action === "show_item") return resourceNames(grammar.registry("item"), token);
      if (action === "show_entity") return resourceNames(grammar.registry("entity_type"), token);
      return [];
    default:
      return [];
  }
}

export function textComponent(grammar: Grammar, line: CommandLine, start: number, root: string) {
  const tag = currentTag(line.prefix, start, root);
  if (!tag) return;
  return textTag(grammar, line, tag);
}

export function textTag(grammar: Grammar, line: CommandLine, tag: Tag) {
  const json = !grammar.supports("1.21.5");
  if (tag.key) {
    const choices = keys(grammar, tag)
      .filter((key) => !tag.used?.has(key))
      .sort();
    return tagSpan(line, tag, choices, undefined, json);
  }

  const field = tag.path.split(".").at(-1) ?? "";
  const usage = `<${field}>`;
  if (formatting.includes(field) || field === "interpret" || field === "hat")
    return tagSpan(line, tag, ["false", "true"], usage);
  return tagSpan(line, tag, values(grammar, tag), usage, json);
}
