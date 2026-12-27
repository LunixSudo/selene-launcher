import type { EditorState } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";
import formats from "#lib/minecraft/data/pack-formats.json";
import { type JsonValue, property } from "./json-context.ts";
import { flag, packSource, type Shape, scalar } from "./pack-schema.ts";
import { DataPack, identifier, strings, usedIdentifiers } from "./pack-values.ts";
import { select } from "./source.ts";

interface Release {
  data: number[];
  resource: number[];
  features: string[];
}

const releases: Record<string, Release> = formats;

function majorNumber(state: EditorState, node: SyntaxNode) {
  const number = node.getChild("Number");
  if (!number || number.to - number.from > 9) return;
  const text = state.sliceDoc(number.from, number.to);
  return /^\d+$/.test(text) ? Number(text) : undefined;
}

function legacyRange(state: EditorState, node: SyntaxNode, threshold: number) {
  const field = property(state, node, "min_format");
  if (!field) return false;
  const major = majorNumber(state, field.getChild("Array") ?? field);
  return major !== undefined && major < threshold;
}

function legacyOverlay(state: EditorState, object: SyntaxNode, threshold: number) {
  // Even one older range requires the legacy field in every overlay.
  let left = 4096;
  for (let node = object.parent?.firstChild; node && left-- > 0; node = node.nextSibling) {
    if (node.name === "Object" && legacyRange(state, node, threshold)) return true;
  }
  return false;
}

function number(value: JsonValue, major?: number, minor?: number) {
  if (value.quoted || major === undefined) return null;
  const label = minor ? `[${major}, ${minor}]` : String(major);
  const prefix = minor && value.prefix ? `[${value.prefix}` : value.prefix;
  return select(value.from, value.to, prefix, [{ label, type: "constant", apply: label }]);
}

function formatPair(major?: number, minor?: number): Shape {
  return {
    complete: (_, value) => number(value, major, minor),
    items: {
      complete: (_, value, state) => {
        const { container, from } = value;
        if (from - container.from > 512) return null;
        const before = state.sliceDoc(container.from, from);
        if (/^\[\s*$/.test(before)) return number(value, major);
        if (/^\[\s*\d+\s*,\s*$/.test(before) && majorNumber(state, container) === major)
          return number(value, minor);
        return null;
      },
    },
  };
}

function enabledFeatures(features: readonly string[]): Shape {
  return {
    complete: (_, value, state) => {
      const used = usedIdentifiers(state, value.container, value.from);
      return strings(
        { ...value, prefix: identifier(value.prefix) },
        features.filter((name) => !used.has(name)),
      );
    },
  };
}

export function packMetadata(path: string, version?: string) {
  const release = version && Object.hasOwn(releases, version) ? releases[version] : undefined;
  const folder = path.split("/").at(-3);
  const kind =
    folder === "datapacks" ? "data" : folder === "resourcepacks" ? "resource" : undefined;
  const [major, minor] = (kind && release?.[kind]) ?? [];
  const pack = new DataPack(version, { registries: {} });
  const modern = pack.supports("1.21.9");
  const overlays = pack.supports("1.20.2");
  const threshold = kind === "resource" ? 65 : 82;
  const single: Shape = { complete: (_, value) => number(value, major) };
  const range = { ...single, fields: { min_inclusive: single, max_inclusive: single } };
  const pair = formatPair(major, minor);
  const bounds = modern ? { min_format: pair, max_format: { ...pair, ...single } } : {};
  const metadata: Shape = {
    fields: (state, node) => ({
      description: scalar,
      ...bounds,
      pack_format: single,
      supported_formats:
        overlays && (!modern || legacyRange(state, node, threshold)) ? range : undefined,
    }),
  };
  const overlay: Shape = {
    fields: (state, node) => ({
      directory: scalar,
      ...bounds,
      formats: !modern || legacyOverlay(state, node, threshold) ? range : undefined,
    }),
  };
  const features = { fields: { enabled: { items: enabledFeatures(release?.features ?? []) } } };
  const filter = { fields: { block: { items: { fields: { namespace: scalar, path: scalar } } } } };
  const language = { entries: { fields: { name: scalar, region: scalar, bidirectional: flag } } };
  return packSource(path, pack, {
    fields: {
      pack: metadata,
      filter: pack.supports("1.19") ? filter : undefined,
      features: kind !== "resource" && pack.supports("1.19.3") ? features : undefined,
      overlays: overlays ? { fields: { entries: { items: overlay } } } : undefined,
      language: kind !== "data" ? language : undefined,
    },
  });
}
