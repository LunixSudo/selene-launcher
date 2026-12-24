import { syntaxTree } from "@codemirror/language";
import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import { jsonPath, propertyName } from "./json-context.ts";
import { identifier } from "./pack-values.ts";
import type { Source } from "./source.ts";

type Fields = Record<string, string>;
type KeyOptions = { names: readonly string[]; format: "id" | "symbol" };
type KeySource = (
  state: EditorState,
  object: SyntaxNode,
  keys: string[],
) => string | readonly string[] | KeyOptions | undefined;
const metadata: Record<string, Fields> = {
  "fabric.mod.json": {
    "": "schemaVersion id version provides environment entrypoints jars languageAdapters mixins accessWidener depends recommends suggests conflicts breaks name description authors contributors contact license icon custom",
    contact: "homepage issues sources email",
    entrypoints: "main client server preLaunch",
  },
  "quilt.mod.json": {
    "": "schema_version quilt_loader minecraft mixin access_widener",
    quilt_loader:
      "group id version metadata entrypoints plugins depends breaks provides repositories",
    "quilt_loader.metadata": "name description contributors contact license icon",
    minecraft: "environment",
  },
  "sounds.json": { "*": "category replace subtitle sounds" },
  "biome.json": {
    "": "has_precipitation temperature temperature_modifier downfall effects carvers features spawners spawn_costs",
  },
};

function schema(path: string): Fields | undefined {
  const name = path.split("/").at(-1) ?? "";
  if (Object.hasOwn(metadata, name)) return metadata[name];
  if (/\/tags\//.test(path)) return { "": "replace values" };
  if (/\/models\//.test(path))
    return { "": "parent textures display elements gui_light ambientocclusion overrides" };
  if (/\/blockstates\//.test(path)) return { "": "variants multipart" };
  if (/\/recipes?\//.test(path))
    return {
      "": "type category group pattern key ingredient ingredients result experience cookingtime show_notification",
    };
  if (/\/advancements?\//.test(path))
    return {
      "": "display parent criteria requirements rewards sends_telemetry_event",
      display: "icon title description background frame show_toast announce_to_chat hidden",
      rewards: "recipes loot experience function",
    };
  if (/\/loot_tables?\//.test(path)) return { "": "type random_sequence pools functions" };
  if (/\.mixins?\.json$/.test(name))
    return {
      "": "required minVersion compatibilityLevel package mixins client server refmap plugin injectors",
    };
  return undefined;
}

function keySpan(state: EditorState, pos: number, explicit: boolean) {
  const before = state.sliceDoc(Math.max(0, pos - 512), pos);
  const match = /[,{]\s*(?:"([^"\\\s]{0,256})|([\w.-]{0,256}))$/.exec(before);
  if (!match) return;
  const quoted = match[1] !== undefined;
  const prefix = match[1] ?? match[2] ?? "";
  if (!quoted && !prefix && !explicit) return;

  const after = state.sliceDoc(pos, Math.min(state.doc.length, pos + 512));
  const tail = quoted
    ? /^[^"\\\s]{0,256}"(?=\s*(?:[:,}\]]|$))|^[\w.-]*(?=\s*(?:[,}\]]|$))/.exec(after)
    : /^[\w.-]*"?(?=\s*(?:[:,}\]]|$))/.exec(after);
  if (!tail) return;
  const colon = /^\s*:/.test(after.slice(tail[0].length)) ? "" : ": ";
  return { from: pos - prefix.length - Number(quoted), to: pos + tail[0].length, prefix, colon };
}

export function jsonKeys(
  path: string,
  fields: Fields | KeySource | undefined = schema(`/${path}`),
): Source {
  return (context) => {
    if (!fields) return null;
    const { state, pos, explicit } = context;
    const span = keySpan(state, pos, explicit);
    if (!span) return null;
    const { from, to, prefix, colon } = span;
    let node = syntaxTree(state).resolveInner(pos, -1);
    if (node.name === "String") return null;
    while (node.name !== "Object" && node.parent) {
      if (node.name === "Array") return null;
      node = node.parent;
    }
    if (node.name !== "Object") return null;
    const keys = jsonPath(state, node);
    if (!keys) return null;
    const parent = keys.join(".");
    const allowed =
      typeof fields === "function"
        ? fields(state, node, keys)
        : Object.hasOwn(fields, parent)
          ? fields[parent]
          : fields["*"];
    if (!allowed) return null;
    const options = typeof allowed === "string" ? allowed.split(" ") : allowed;
    const format = "format" in options ? options.format : undefined;
    const names = "names" in options ? options.names : options;
    const used = new Set<string>();
    for (const entry of node.getChildren("Property")) {
      const field = entry.getChild("PropertyName");
      if (!field || field.from === from) continue;
      const name = propertyName(state, entry);
      if (name) used.add(format === "id" ? identifier(name) : name);
    }
    const start = format === "symbol" ? prefix : prefix.toLowerCase();
    const matches = [];
    for (const key of names) {
      const label = format === "id" ? identifier(key) : key;
      if (used.has(label)) continue;
      const name = format === "symbol" ? label : label.toLowerCase();
      if (!name.startsWith(start) && !(format === "id" && name.startsWith(`minecraft:${start}`)))
        continue;
      matches.push({ label, type: "property", apply: JSON.stringify(label) + colon });
    }
    return matches.length ? { from, to, options: matches, filter: false } : null;
  };
}
