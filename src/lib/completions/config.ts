import type { Text } from "@codemirror/state";
import { currentLine, type Source, select, values } from "./source.ts";

function yamlParents(doc: Text, line: number, indent: number) {
  const parents: string[] = [];
  for (let n = line - 1; indent > 0 && n >= 1; n--) {
    const match = /^(\s*)([^#:\s][^:]*):\s*(?:#.*)?$/.exec(doc.line(n).text);
    if (!match?.[2]) continue;
    const width = match[1]?.length ?? 0;
    if (width < indent) {
      parents.unshift(match[2]);
      indent = width;
    }
  }
  return parents;
}

function pluginFields(name: string, parents: string[]) {
  const [first, second] = parents;
  if (name === "plugin.yml" || name === "paper-plugin.yml") {
    if (parents.length === 0) {
      const shared =
        "name version main api-version description author authors website prefix load permissions";
      return name === "plugin.yml"
        ? `${shared} commands depend softdepend loadbefore libraries provides`
        : `${shared} bootstrapper loader dependencies`;
    }
    if (first === "commands" && name === "plugin.yml" && parents.length === 2)
      return "description usage aliases permission permission-message";
    if (first === "permissions" && parents.length === 2) return "description default children";
    if (name === "paper-plugin.yml" && first === "dependencies") {
      if (parents.length === 1) return "bootstrap server";
      if (parents.length === 3) return "load required join-classpath";
    }
  }
  if (name === "bukkit.yml") {
    if (!first) return "settings spawn-limits ticks-per autosave aliases chunk-gc worlds";
    if (first === "spawn-limits" && !second)
      return "monsters animals water-animals water-ambient water-underground-creature axolotls ambient";
    if (first === "ticks-per" && !second)
      return "animal-spawns monster-spawns water-spawns water-ambient-spawns ambient-spawns autosave";
  }
  if (name === "paper-global.yml" && !first)
    return "anticheat block-updates chunk-loading-advanced chunk-loading-basic chunk-system collisions commands console item-validation logging messages misc packet-limiter player-auto-save proxies scoreboards spam-limiter timings unsupported-settings watchdog";
  if (name === "spigot.yml" && !first)
    return "settings messages commands players world-settings advancements stats";
  return "";
}

export function yaml(name: string): Source {
  return (context) => {
    const { line, before, after } = currentLine(context);
    const match = /^(\s*)([\w.-]*)(?::\s*([\w.-]*))?$/.exec(before);
    if (!match) return null;
    const key = match[2] ?? "";
    const parents = yamlParents(context.state.doc, line.number, match[1]?.length ?? 0);
    if (match[3] !== undefined) {
      if (key === "default" && parents[0] === "permissions")
        return values(context, ["op", "not op", "true", "false"]);
      if (key === "load" && !parents.length && name.endsWith("plugin.yml"))
        return values(context, ["STARTUP", "POSTWORLD"]);
      if (["enabled", "disabled", "required", "join-classpath"].includes(key))
        return values(context, ["false", "true"]);
      return null;
    }
    if (!key && !context.explicit) return null;
    const fields = pluginFields(name, parents);
    if (!fields) return null;
    const tail = /^[\w.-]*/.exec(after)?.[0] ?? "";
    const delimiter = /^\s*:/.test(after.slice(tail.length)) ? "" : ": ";
    return select(
      context.pos - key.length,
      context.pos + tail.length,
      key,
      fields.split(" ").map((label) => ({
        label,
        type: "property",
        apply: label + delimiter,
        follow: ["load", "default"].includes(label),
      })),
    );
  };
}

export function modsToml(context: Parameters<Source>[0]) {
  const { before, after, line } = currentLine(context);
  const match = /^\s*([\w.-]*)$/.exec(before);
  if (!match || (!context.explicit && !match[1])) return null;
  let section = "";
  for (let n = line.number - 1; n > 0; n--) {
    const name = /^\s*\[+([\w.-]+)\]+/.exec(context.state.doc.line(n).text)?.[1];
    if (name) {
      section = name;
      break;
    }
  }
  let fields = "";
  if (!section) fields = "modLoader loaderVersion license issueTrackerURL showAsResourcePack";
  else if (section === "mods")
    fields =
      "modId version displayName updateJSONURL displayURL logoFile logoBlur credits authors description displayTest";
  else if (section.startsWith("dependencies."))
    fields = "modId mandatory type versionRange ordering side";
  if (!fields) return null;
  const prefix = match[1] ?? "";
  const tail = /^[\w.-]*/.exec(after)?.[0] ?? "";
  const delimiter = /^\s*=/.test(after.slice(tail.length)) ? "" : " = ";
  return select(
    context.pos - prefix.length,
    context.pos + tail.length,
    prefix,
    fields.split(" ").map((label) => ({ label, type: "property", apply: label + delimiter })),
  );
}
