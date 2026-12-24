import type { CommandLine } from "./command-line.ts";
import type { Candidate } from "./commands.ts";
import { componentTag } from "./component-values.ts";
import type { Field } from "./fields.ts";
import type { Grammar, Step } from "./grammar.ts";
import { currentTag, tagSpan } from "./snbt.ts";
import { resourceNames } from "./values.ts";

function floats(...names: string[]): Step[] {
  return names.map((name) => ({ name, parser: "float" }));
}

const destination = [
  ...floats("destination_x", "destination_y", "destination_z"),
  { name: "arrival_in_ticks", parser: "integer" },
];
const origin = [...floats("origin_x", "origin_y", "origin_z"), ...destination];
const positional = new Map<string, Step[]>([
  ["dust", floats("red", "green", "blue", "scale")],
  [
    "dust_color_transition",
    floats("from_red", "from_green", "from_blue", "scale", "to_red", "to_green", "to_blue"),
  ],
  ["sculk_charge", floats("roll")],
  ["shriek", [{ name: "delay", parser: "integer" }]],
  ["item", [{ name: "item", parser: "item_stack" }]],
]);

const blocks = new Set(["block", "falling_dust", "block_marker", "dust_pillar", "block_crumble"]);
const blockState = [{ name: "block_state", parser: "block_state" }];

// The command report treats the particle name and its parameters as a single argument.
export function particleInputs(grammar: Grammar, word: string): readonly Step[] {
  if (grammar.legacy || grammar.supports("1.20.5")) return [];
  const id = word.replace(/^minecraft:/, "");
  if (!grammar.registry("particle_type").includes(id)) return [];
  if (blocks.has(id)) return blockState;
  if (id === "vibration") return grammar.supports("1.19") ? destination : origin;
  return positional.get(id) ?? [];
}

function particleKeys(grammar: Grammar, id: string): readonly string[] {
  if (blocks.has(id)) return ["block_state"];
  switch (id) {
    case "dust":
      return ["color", "scale"];
    case "dust_color_transition":
      return ["from_color", "scale", "to_color"];
    case "item":
      return ["item"];
    case "entity_effect":
    case "tinted_leaves":
      return ["color"];
    case "vibration":
      return ["destination", "arrival_in_ticks"];
    case "shriek":
      return ["delay"];
    case "sculk_charge":
      return ["roll"];
    case "trail":
      return grammar.supports("1.21.4") ? ["target", "color", "duration"] : ["target", "color"];
  }
  if (grammar.supports("1.21.9")) {
    switch (id) {
      case "flash":
        return ["color"];
      case "dragon_breath":
        return ["power"];
      case "effect":
      case "instant_effect":
        return ["power", "color"];
    }
  }
  return [];
}

const optionalData = new Set(["effect", "instant_effect", "dragon_breath"]);

export function particleHint(
  grammar: Grammar,
  label: string,
): Omit<Candidate, "label"> | undefined {
  if (grammar.legacy) return;
  if (!grammar.supports("1.20.5")) {
    const inputs = particleInputs(grammar, label);
    if (inputs.length)
      return {
        detail: inputs.map((step) => `<${step.name}>`).join(" "),
        separator: " ",
        follow: inputs[0]?.parser === "block_state" || inputs[0]?.parser === "item_stack",
      };
    return;
  }
  const id = label.replace(/^minecraft:/, "");
  const keys = particleKeys(grammar, id);
  if (!keys.length) return;
  const optional = optionalData.has(id);
  return {
    detail: `{${keys.join(", ")}}`,
    separator: optional ? " " : "{",
    follow: !optional,
  };
}

const channels = ["red", "green", "blue", "alpha"];
const coordinates = ["x", "y", "z"];

export function particleField(
  grammar: Grammar,
  line: CommandLine,
  open: number,
): Field | undefined {
  if (!grammar.supports("1.20.5")) return;
  const id = line.prefix.slice(0, open).replace(/^minecraft:/, "");
  if (!grammar.registry("particle_type").includes(id)) return;
  const tag = currentTag(line.prefix, open, "particle");
  if (!tag) return;
  const { key, path, used, token, index } = tag;
  const component = "particle.item.components.";
  if (path.startsWith(component)) {
    return componentTag(grammar, line, tag.ownerId ?? "", {
      ...tag,
      path: path.slice(component.length).replace(/^minecraft:/, ""),
    });
  }
  const names = (registry: string) => resourceNames(grammar.registry(registry), token);
  const fields = (keys: readonly string[]) =>
    tagSpan(
      line,
      tag,
      keys.filter((name) => !used?.has(name)),
    );
  const properties = "particle.block_state.Properties";
  if ((key && path === properties) || path.startsWith(`${properties}.`)) {
    const options = grammar.blockProperties(tag.ownerId ?? "");
    if (!options) return;
    if (key) return fields(Object.keys(options));
    const name = path.slice(properties.length + 1);
    if (Object.hasOwn(options, name))
      return tagSpan(line, tag, options[name] ?? [], undefined, true);
    return;
  }
  if (key) {
    switch (path) {
      case "particle":
        return fields(particleKeys(grammar, id));
      case "particle.block_state":
        return fields(["Name", "Properties"]);
      case "particle.item":
        return fields(["id", "count", "components"]);
      case "particle.item.components":
        return fields(names("data_component_type"));
      case "particle.destination":
        return fields(["type", "pos"]);
    }
    return;
  }
  switch (path) {
    case "particle.block_state":
    case "particle.block_state.Name":
      return tagSpan(line, tag, names("block"));
    case "particle.item":
    case "particle.item.id":
      return tagSpan(line, tag, names("item"));
    case "particle.destination.type":
      return tagSpan(line, tag, ["block"]);
    case "particle.block_state.Properties":
    case "particle.destination":
      return tagSpan(line, tag, ["{"]);
    case "particle.destination.pos":
    case "particle.target":
      return tagSpan(line, tag, ["["]);
  }
  let name = path.split(".").at(-1);
  if (index !== undefined) {
    const point = path === "particle.target[]" || path === "particle.destination.pos[]";
    const alpha = id === "entity_effect" || id === "flash" || id === "tinted_leaves";
    name = point ? coordinates[index] : index === 3 && !alpha ? undefined : channels[index];
  }
  return name ? tagSpan(line, tag, [], `<${name}>`) : undefined;
}
