import type { CommandLine } from "./command-line.ts";
import { componentKeys, enchantmentKeys } from "./component-keys.ts";
import type { Field } from "./fields.ts";
import type { Grammar } from "./grammar.ts";
import { componentChoices } from "./item-components.ts";
import { currentTag, type Tag, tagSpan } from "./snbt.ts";
import { textTag } from "./text-component.ts";
import { resourceNames } from "./values.ts";

function names(grammar: Grammar, item: string, { path, token }: Tag) {
  const values = componentChoices(grammar, item, path);
  if (values === "boolean") return ["false", "true"];
  if (values === "list") return ["["];
  if (values === "compound") return ["{"];
  if (!("registry" in values)) return values;
  const ids = resourceNames(grammar.registry(values.registry), token, !!values.form);
  return values.form === "tag" ? ids.filter((id) => id.startsWith("#")) : ids;
}

export function componentValue(
  grammar: Grammar,
  line: CommandLine,
  item: string,
  name: string,
  start: number,
): Field | undefined {
  const component = name.replace(/^minecraft:/, "");
  const tag = currentTag(line.prefix, start, component);
  if (!tag) return;
  return componentTag(grammar, line, item, tag);
}

export function componentTag(
  grammar: Grammar,
  line: CommandLine,
  item: string,
  tag: Tag,
): Field | undefined {
  const component = tag.path.split(/[.[]/, 1)[0];
  if (!component || component === "custom_data") return;
  if (grammar.supports("1.21.5") && ["custom_name", "item_name", "lore"].includes(component))
    return textTag(grammar, line, tag);
  const { path, used, token, quote } = tag;
  if (tag.key) {
    const keys = componentKeys(grammar, item, path).filter(
      (key) => !used?.has(key) && !key.startsWith("#"),
    );
    return tagSpan(
      line,
      tag,
      resourceNames(keys, token),
      enchantmentKeys(grammar, path) ? "<enchantment>" : undefined,
    );
  }

  const dot = path.lastIndexOf(".");
  const parent = path.slice(0, dot);
  if (dot >= 0 && enchantmentKeys(grammar, parent)) return tagSpan(line, tag, [], "<level>");
  const key = path.slice(dot + 1).replace(/\[\]$/, "");
  const options = names(grammar, item, tag);
  if (
    Array.isArray(options) &&
    (quote || token.length) &&
    (options[0] === "{" || options[0] === "[")
  )
    return;
  return tagSpan(line, tag, options, `<${key}>`);
}
