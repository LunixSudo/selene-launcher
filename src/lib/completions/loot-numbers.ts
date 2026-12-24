import { stringProperty } from "./json-context.ts";
import { enumeration, type Fields, id, range, type Shape, scalar } from "./pack-schema.ts";
import type { DataPack } from "./pack-values.ts";

export function levelValue(pack: DataPack) {
  const level: Shape = {};
  const registry = "enchantment_level_based_value_type";
  const type = id(registry);
  const fields: Record<string, Fields> = {
    linear: { base: scalar, per_level_above_first: scalar },
    clamped: { value: level, min: scalar, max: scalar },
    fraction: { numerator: level, denominator: level },
    exponent: { base: level, power: level },
    levels_squared: { added: scalar },
    lookup: { values: scalar, fallback: level },
  };
  level.fields = (state, node) => {
    const kind = stringProperty(state, node, "type");
    return kind && pack.registry(registry).includes(kind) ? { type, ...fields[kind] } : { type };
  };
  return level;
}

export function numberProviders(pack: DataPack, condition: Shape, entity: Shape) {
  if (!pack.supports("1.14")) return { integer: range, decimal: range };
  const split = pack.supports("26.3");
  const integer: Shape = split ? id("context_int_provider") : {};
  const decimal: Shape = split ? id("context_float_provider") : integer;
  const target: Shape = {
    ...entity,
    fields(state, node) {
      const kind = stringProperty(state, node, "type");
      return {
        type: id("loot_score_provider_type"),
        target: kind === "context" ? entity : undefined,
        name: kind === "fixed" ? scalar : undefined,
      };
    },
  };

  function define(number: Shape, key: string) {
    const registry = `${key}_type`;
    const choices = pack.supports("1.17")
      ? pack.registry(registry)
      : ["uniform", "binomial", "constant"];
    const type = pack.supports("1.17")
      ? id(registry)
      : enumeration(...choices.map((name) => `minecraft:${name}`));
    const input = { input: number };
    const pair = { left: number, right: number };
    const inputs: Shape = { ...id(key, "mixed"), items: number };
    const group = { inputs };
    const fields: Record<string, Fields> = {
      abs: input,
      add: group,
      avg: group,
      binomial: { n: integer, p: decimal },
      ceil: input,
      conditional: { condition, on_true: number, on_false: number },
      constant: { value: scalar },
      cos: input,
      div: pair,
      enchantment_level: { amount: levelValue(pack) },
      environment_attribute: { attribute: id("environment_attribute") },
      floor: input,
      floor_div: pair,
      floor_mod: pair,
      from_float: { input: decimal },
      from_int: { input: integer },
      length: group,
      max: group,
      min: group,
      mod: pair,
      mul: group,
      negate: input,
      number_dispatcher: {
        cases: { items: { fields: { condition, value: number } } },
        default: number,
      },
      pow: { base: number, exponent: number },
      round: input,
      score: { target, score: scalar, ...(split ? { fallback: number } : { scale: scalar }) },
      sin: input,
      sqrt: input,
      storage: {
        storage: id("storage"),
        path: scalar,
        ...(split ? { fallback: number } : { scale: scalar }),
      },
      sub: pair,
      sum: { summands: { items: number } },
      truncate: input,
      uniform: { min: number, max: number },
      weighted_list: { distribution: { items: { fields: { data: number, weight: scalar } } } },
    };
    number.fields = (state, node) => {
      const kind = stringProperty(state, node, "type");
      if (!kind) return { type, min: number, max: number };
      return choices.includes(kind) ? { type, ...fields[kind] } : { type };
    };
    inputs.fields = number.fields;
  }

  define(integer, split ? "context_int_provider" : "loot_number_provider");
  if (split) define(decimal, "context_float_provider");
  return { integer, decimal };
}
