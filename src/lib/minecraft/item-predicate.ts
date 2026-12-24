import type { CommandLine } from "./command-line.ts";
import { componentTag } from "./component-values.ts";
import { type DataShape, range } from "./data-shape.ts";
import type { Field } from "./fields.ts";
import type { Grammar } from "./grammar.ts";
import { itemPredicate } from "./item-filter.ts";
import { currentTag, type Tag, tagSpan } from "./snbt.ts";
import { resourceNames } from "./values.ts";

const filters = new WeakMap<Grammar, DataShape>();

function filterFor(grammar: Grammar) {
  let filter = filters.get(grammar);
  if (!filter) {
    filter = itemPredicate(grammar);
    filters.set(grammar, filter);
  }
  return filter;
}

function property(shape: DataShape, key: string) {
  const name = shape.namespaced ? key.replace(/^minecraft:/, "") : key;
  return shape.fields && Object.hasOwn(shape.fields, name) ? shape.fields[name] : undefined;
}

export function predicateNames(
  grammar: Grammar,
  field: Omit<Field, "values">,
  line: CommandLine,
): Field {
  const all = [...grammar.registry("data_component_type"), "count"].sort();
  const predicates = filterFor(grammar).fields?.predicates?.fields ?? {};
  const suffix = line.current.text[field.to - line.current.start];
  const values: string[] = [];
  for (const name of resourceNames(all, field.prefix)) {
    if (suffix !== "=" && suffix !== "~") values.push(name);
    if (suffix !== "~") values.push(`${name}=`);
    const key = name.replace(/^minecraft:/, "");
    if (suffix !== "=" && (key === "count" || Object.hasOwn(predicates, key)))
      values.push(`${name}~`);
  }
  const to = field.to + Number(suffix === "=" || suffix === "~");
  return { ...field, to, values, usage: "<component>" };
}

function options(grammar: Grammar, shape: DataShape, tag: Tag) {
  const { value } = shape;
  if (value === "boolean") return ["false", "true"];
  if (value && "choices" in value) return value.choices;
  if (value)
    return resourceNames(grammar.registry(value.registry), tag.token, value.form === "mixed");
  if (tag.quote || tag.token) return [];
  if (shape.items) return ["["];
  return shape.fields || shape.components ? ["{"] : [];
}

export function itemFilterField(
  grammar: Grammar,
  line: CommandLine,
  tag: Tag,
  shape = filterFor(grammar),
  name = "item_filter",
): Field | undefined {
  const path = tag.path.replaceAll("[]", ".[]").split(".").filter(Boolean);
  for (const [index, part] of path.entries()) {
    if (shape.components) {
      const component = path
        .slice(index)
        .join(".")
        .replaceAll(".[]", "[]")
        .replace(/^minecraft:/, "");
      return componentTag(grammar, line, tag.ownerId ?? "", { ...tag, path: component });
    }
    const next = part === "[]" ? shape.items : property(shape, part);
    if (!next) return;
    if (part !== "[]") name = part;
    shape = next;
  }

  if (tag.key) {
    const keys = shape.components
      ? grammar.registry("data_component_type")
      : Object.keys(shape.fields ?? {});
    const unused = keys.filter((key) => !tag.used?.has(key));
    return tagSpan(
      line,
      tag,
      shape.namespaced || shape.components ? resourceNames(unused, tag.token) : unused,
    );
  }
  return tagSpan(line, tag, options(grammar, shape, tag), `<${name}>`);
}

export function predicateValue(
  grammar: Grammar,
  line: CommandLine,
  component: string,
  start: number,
) {
  const tag = currentTag(line.prefix, start, "");
  const name = component.replace(/^minecraft:/, "");
  const predicates = filterFor(grammar).fields?.predicates;
  const shape = name === "count" ? range : predicates && property(predicates, name);
  if (!tag || !shape) return;
  return itemFilterField(grammar, line, tag, shape, name);
}
