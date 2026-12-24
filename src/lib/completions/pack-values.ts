import type { CompletionResult } from "@codemirror/autocomplete";
import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import type { CommandResources } from "#lib/local-servers.ts";
import type { Form } from "#lib/minecraft/data-shape.ts";
import { GameData, type GameTables } from "#lib/minecraft/registries.ts";
import { type JsonValue, property } from "./json-context.ts";
import { type Choice, select } from "./source.ts";

export function identifier(id: string) {
  if (id.includes(":")) return id;
  return id.startsWith("#") ? `#minecraft:${id.slice(1)}` : `minecraft:${id}`;
}

export function usedIdentifiers(state: EditorState, array: SyntaxNode, from: number) {
  const used = new Set<string>();
  let left = 4096;
  for (let node = array.firstChild; node && left-- > 0; node = node.nextSibling) {
    const value = node.name === "Object" ? property(state, node, "id")?.getChild("String") : node;
    if (value?.name === "String" && value.from !== from && value.to - value.from <= 258)
      used.add(identifier(state.sliceDoc(value.from + 1, value.to - 1)));
  }
  return used;
}

export function boolean(value: JsonValue) {
  if (value.quoted) return null;
  return select(value.from, value.to, value.prefix, [
    { label: "false", type: "keyword", apply: "false" },
    { label: "true", type: "keyword", apply: "true" },
  ]);
}

export function strings(value: JsonValue, options: readonly string[]) {
  return select(
    value.from,
    value.to,
    value.prefix,
    options.map((label) => ({
      label,
      type: "enum",
      apply: JSON.stringify(label),
    })),
  );
}

interface PackFile {
  registry: string;
  id: string;
}

export class DataPack extends GameData {
  private readonly file?: PackFile;
  private sequences?: ReadonlySet<string>;

  constructor(
    version: string | undefined,
    tables: GameTables,
    resources?: Promise<CommandResources | undefined>,
    file?: PackFile,
  ) {
    super(version ?? "", tables);
    this.file = file;
    void resources?.then((world) => {
      if (!world) return;
      this.setResources(world);
      this.sequences = undefined;
    });
  }

  private sequenceNames() {
    this.sequences ??= new Set([...this.registry("sequence"), ...this.registry("loot_table")]);
    return this.sequences;
  }

  names(
    value: JsonValue,
    key: string,
    form: Form = "id",
    skip?: ReadonlySet<string>,
  ): CompletionResult | null {
    const { from, to } = value;
    const prefix = value.prefix.toLowerCase();
    const options: Choice[] = [];
    const tags: Choice[] = [];
    const names = key === "sequence" ? this.sequenceNames() : this.registry(key);
    const self = this.file?.registry === key ? this.file.id : undefined;
    for (const id of names) {
      const tag = id.startsWith("#");
      if (tag && form === "id") continue;
      if (!tag && (form === "tag" || form === "bareTag")) continue;
      const name = form === "bareTag" ? id.slice(1) : id;
      const label = identifier(name);
      if (label === self) continue;
      if ((!name.startsWith(prefix) && !label.startsWith(prefix)) || skip?.has(label)) continue;
      const item = { label, type: "enum", apply: JSON.stringify(label) };
      if (tag) tags.push(item);
      else options.push(item);
    }
    options.push(...tags);
    return options.length ? { from, to, options, filter: false } : null;
  }
}
