export type Form = "id" | "mixed" | "tag" | "bareTag";

export interface DataShape {
  fields?: Record<string, DataShape | undefined>;
  items?: DataShape;
  namespaced?: boolean;
  components?: boolean;
  value?: "boolean" | { registry: string; form: Form } | { choices: readonly string[] };
}

export const scalar: DataShape = {};
export const flag: DataShape = { value: "boolean" };
export const range: DataShape = { fields: { min: scalar, max: scalar } };

export function enumeration(...choices: string[]): DataShape {
  return { value: { choices } };
}

export function id(registry: string, form: Form = "id"): DataShape {
  return { value: { registry, form } };
}

export function ids(registry: string): DataShape {
  return { ...id(registry, "mixed"), items: id(registry) };
}

export function keyed<T>(keys: readonly string[], entry: T) {
  return {
    namespaced: true,
    fields: Object.fromEntries(
      keys.filter((name) => !name.startsWith("#")).map((name) => [name, entry]),
    ),
  };
}
