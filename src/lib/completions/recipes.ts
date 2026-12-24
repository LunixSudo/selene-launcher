import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import { componentFields, componentValue } from "./item-components.ts";
import { jsonKeys } from "./json.ts";
import { jsonValue, property, rootObject, stringProperty } from "./json-context.ts";
import { boolean, type DataPack, strings } from "./pack-values.ts";
import type { Source } from "./source.ts";

const cooking = new Set(["smelting", "blasting", "smoking", "campfire_cooking"]);
const special = new Map([
  ["crafting_decorated_pot", "front back left right"],
  ["crafting_imbue", "source material"],
  ["crafting_dye", "target dye"],
  ["crafting_special_bannerduplicate", "banner"],
  ["crafting_special_bookcloning", "source material"],
  ["crafting_special_firework_rocket", "shell fuel star"],
  ["crafting_special_firework_star", "dye fuel shapes trail twinkle"],
  ["crafting_special_firework_star_fade", "dye target"],
  ["crafting_special_mapextending", "map material"],
  ["crafting_special_shielddecoration", "banner target"],
]);

function recipeFields(pack: DataPack, type: string) {
  const category = pack.supports("1.19.3") ? "type category" : "type";
  if (cooking.has(type)) return `${category} group ingredient result experience cookingtime`;
  switch (type) {
    case "crafting_shaped":
      return `${category} group pattern key result${pack.supports("1.19.4") ? " show_notification" : ""}`;
    case "crafting_shapeless":
      return `${category} group ingredients result`;
    case "crafting_transmute":
      return (
        `${category} group input material result` +
        (pack.supports("26.1") ? " material_count add_material_count_to_result" : "")
      );
    case "stonecutting":
      return pack.supports("1.20.5")
        ? "type group ingredient result"
        : "type group ingredient result count";
    case "smithing":
      return "type base addition result";
    case "smithing_transform":
      return "type template base addition result";
    case "smithing_trim":
      return pack.supports("1.21.5")
        ? "type template base addition pattern"
        : "type template base addition";
    case "brewing":
      return "type input reagent output";
    default: {
      const fields = special.get(type);
      if (fields && pack.supports("26.1")) return `${category} group ${fields} result`;
      return type.startsWith("crafting_") ? category : "type";
    }
  }
}

function symbols(state: EditorState, root: SyntaxNode) {
  const array = property(state, root, "pattern")?.getChild("Array");
  if (!array || array.to - array.from > 512) return;
  const keys = new Set<string>();
  for (const row of array.getChildren("String")) {
    const text = state.sliceDoc(row.from + 1, row.to - 1);
    if (text.includes("\\")) continue;
    for (const symbol of text) if (symbol !== " ") keys.add(symbol);
  }
  return { format: "symbol" as const, names: [...keys] };
}

function ingredient(type: string, keys: string[]) {
  if (type === "crafting_shaped")
    return keys.length === 2 && keys[0] === "key" && keys[1]?.length === 1;
  if (type === "crafting_shapeless")
    return keys.length === 2 && keys[0] === "ingredients" && keys[1] === "[]";
  if (type === "brewing")
    return (
      keys.length === 2 && (keys[0] === "input" || keys[0] === "reagent") && keys[1] === "item"
    );
  if (type === "crafting_special_firework_star" && keys[0] === "shapes")
    return keys.length === 2 && ["burst", "creeper", "large_ball", "star"].includes(keys[1] ?? "");
  if (keys.length !== 1) return false;
  const field = keys[0] ?? "";
  if (type === "stonecutting" || cooking.has(type)) return field === "ingredient";
  if (type.startsWith("smithing"))
    return (
      field === "base" || field === "addition" || (field === "template" && type !== "smithing")
    );
  if (type === "crafting_transmute") return field === "input" || field === "material";
  return field !== "shapes" && special.get(type)?.split(" ").includes(field);
}

function ingredientForm(type: string, keys: string[]) {
  if (ingredient(type, keys)) return "mixed";
  if (keys.at(-1) === "[]" && ingredient(type, keys.slice(0, -1))) return "id";
  return undefined;
}

function stack(type: string, pack: DataPack) {
  if (type === "smithing_trim") return;
  if (type === "brewing") return "output";
  if ((cooking.has(type) || type === "stonecutting") && !pack.supports("1.20.5")) return;
  if (type === "crafting_transmute" && !pack.supports("1.21.5")) return;
  return "result";
}

function recipeType(state: EditorState, pack: DataPack) {
  const root = rootObject(state);
  const type = root && stringProperty(state, root, "type");
  return type && pack.registry("recipe_serializer").includes(type) ? type : undefined;
}

export function recipeSource(path: string, pack: DataPack): Source {
  const direct = pack.supports("1.21.2");
  const components = pack.supports("1.20.5");
  const stackId = components ? "id" : "item";
  const keys = jsonKeys(path, (state, obj, fields) => {
    const type = recipeType(state, pack);
    if (!fields.length) return type ? recipeFields(pack, type) : "type";
    if (!type) return;
    const field = fields.join(".");
    if (type === "crafting_shaped" && field === "key") {
      const root = rootObject(state);
      return root ? symbols(state, root) : undefined;
    }
    if (!direct && ingredientForm(type, fields)) {
      if (property(state, obj, "item") || property(state, obj, "tag")) return;
      return "item tag";
    }
    if (type === "brewing") {
      if (field === "input" || field === "reagent") return "item potion_contents";
      if (field === "input.potion_contents" || field === "reagent.potion_contents")
        return "potions";
    }
    if (type === "crafting_transmute" && field === "material_count" && pack.supports("26.1"))
      return "min max";
    if (type === "crafting_special_firework_star" && field === "shapes" && pack.supports("26.1"))
      return "burst creeper large_ball star";
    const output = stack(type, pack);
    if (output && fields[0] === output) {
      if (fields.length === 1) {
        if (!components) return "item count";
        return cooking.has(type) || type === "brewing" ? "id components" : "id count components";
      }
      if (components && fields[1] === "components")
        return componentFields(pack, state, obj, fields.slice(2));
    }
    return undefined;
  });
  return (context) => {
    const value = jsonValue(context);
    if (!value) return keys(context);
    const fields = value.path;
    const field = fields.join(".");
    if (field === "type") return pack.names(value, "recipe_serializer");
    const type = recipeType(context.state, pack);
    if (!type) return null;
    if (field === "category" && pack.supports("1.19.3")) {
      if (cooking.has(type)) return strings(value, ["blocks", "food", "misc"]);
      if (type.startsWith("crafting_"))
        return strings(value, ["building", "equipment", "misc", "redstone"]);
    }
    if (field === "show_notification" && type === "crafting_shaped" && pack.supports("1.19.4"))
      return boolean(value);
    if (
      field === "add_material_count_to_result" &&
      type === "crafting_transmute" &&
      pack.supports("26.1")
    )
      return boolean(value);
    if (type === "smithing_trim" && field === "pattern" && pack.supports("1.21.5"))
      return pack.names(value, "trim_pattern");
    if (direct) {
      const form = ingredientForm(type, fields);
      if (form) return pack.names(value, "item", form);
    } else if (ingredientForm(type, fields.slice(0, -1))) {
      if (fields.at(-1) === "item") return pack.names(value, "item");
      if (fields.at(-1) === "tag") return pack.names(value, "item", "bareTag");
    }
    if (type === "brewing" && /^(input|reagent)\.potion_contents\.potions$/.test(field))
      return pack.names(value, "potion", "mixed");
    const output = stack(type, pack);
    if (!output && field === "result" && type !== "smithing_trim") return pack.names(value, "item");
    if (output && fields[0] === output) {
      if (fields.length === 2 && fields[1] === stackId) return pack.names(value, "item");
      if (components && fields[1] === "components")
        return componentValue(pack, context.state, value, fields.slice(2));
    }
    return null;
  };
}
