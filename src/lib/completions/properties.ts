import type { Text } from "@codemirror/state";
import { releaseOrder } from "#lib/minecraft/registries.ts";
import { currentLine, type Source, select } from "./source.ts";

const boolean = ["false", "true"];

function serverFields(version: string | undefined) {
  const since = (release: string) => !version || releaseOrder.compare(version, release) >= 0;
  const fields = new Map<string, readonly string[]>();
  function add(keys: string, options: readonly string[] = []) {
    for (const key of keys.trim().split(/\s+/)) fields.set(key, options);
  }

  add("difficulty", ["easy", "hard", "normal", "peaceful"]);
  add("gamemode", ["adventure", "creative", "spectator", "survival"]);
  if (since("1.19")) {
    const presets = [
      "normal",
      "flat",
      "large_biomes",
      "amplified",
      "single_biome_surface",
      "debug_all_block_states",
    ];
    if (since("26.2")) presets.push("flat_all_dimensions");
    add(
      "level-type",
      presets.map((preset) => `minecraft:${preset}`),
    );
  } else add("level-type", ["default", "flat", "largebiomes", "amplified"]);
  add("function-permission-level op-permission-level", ["0", "1", "2", "3", "4"]);
  add(
    "allow-flight broadcast-console-to-ops enforce-whitelist force-gamemode generate-structures hardcore prevent-proxy-connections use-native-transport white-list",
    boolean,
  );
  add(
    "generator-settings level-name level-seed max-players max-tick-time max-world-size motd network-compression-threshold player-idle-timeout resource-pack resource-pack-sha1 spawn-protection view-distance",
  );
  if (!since("1.17")) add("max-build-height");
  if (!since("1.18")) add("snooper-enabled", boolean);
  if (!since("1.21.2")) add("spawn-animals spawn-npcs", boolean);
  if (!since("1.21.9")) add("allow-nether enable-command-block pvp spawn-monsters", boolean);
  if (since("1.16")) {
    add("enable-jmx-monitoring enable-status sync-chunk-writes", boolean);
    add("entity-broadcast-range-percentage");
  }
  if (since("1.16.2")) add("rate-limit");
  if (since("1.16.4")) add("text-filtering-config");
  if (since("1.17")) {
    add("resource-pack-prompt");
    add("require-resource-pack", boolean);
  }
  if (since("1.18")) {
    add("hide-online-players", boolean);
    add("simulation-distance");
  }
  if (since("1.19")) {
    add("max-chained-neighbor-updates");
    add("enforce-secure-profile", boolean);
    if (!since("1.19.3")) add("previews-chat", boolean);
  }
  if (since("1.19.3")) add("initial-disabled-packs initial-enabled-packs");
  if (since("1.20.2")) add("log-ips", boolean);
  if (since("1.20.3")) add("resource-pack-id");
  if (since("1.20.5")) {
    add("accepts-transfers", boolean);
    add("region-file-compression", ["deflate", "lz4", "none"]);
  }
  if (since("1.21")) add("bug-report-link");
  if (since("1.21.2")) add("text-filtering-version pause-when-empty-seconds");
  if (since("1.21.9")) {
    add("enable-code-of-conduct", boolean);
    add("status-heartbeat-interval");
  }
  if (since("26.2")) add("chat-spam-threshold-seconds command-spam-threshold-seconds");
  if (since("26.4")) {
    add("enable-legacy-status", boolean);
    add("allowed-connection-ids key-rotation-period-seconds status-contact-details");
  }
  return fields;
}

function continued(text: string) {
  return /(?:^|[^\\])(?:\\\\)*\\$/.test(text);
}

function existingKeys(doc: Text, skip: number) {
  const existing = new Set<string>();
  let continuation = false;
  let number = 0;
  for (const text of doc.iterLines()) {
    number++;
    if (number === skip && continuation) return null;
    if (!continuation && /^\s*[#!]/.test(text)) continue;
    if (!continuation && number !== skip) {
      const match = /^\s*([\w.-]+)(?:\s|=|:)/.exec(text);
      if (match?.[1]) existing.add(match[1]);
    }
    continuation = continued(text);
  }
  return existing;
}

export function properties(version?: string): Source {
  const fields = serverFields(version);
  const keys = Array.from(fields.keys()).sort();
  return (context) => {
    const { state, pos, explicit } = context;
    const { line, before, after } = currentLine(context);
    if (/^\s*[!#]/.test(line.text)) return null;
    const value = /^\s*([\w.-]+)(?:\s*[=:]\s*|\s+)([\w.\\:-]*)$/.exec(before);
    if (value?.[1]) {
      const options = fields.get(value[1]);
      if (!options?.length) return null;
      if (
        line.number > 1 &&
        continued(state.doc.line(line.number - 1).text) &&
        !existingKeys(state.doc, line.number)
      )
        return null;
      const prefix = value[2] ?? "";
      const tail = /^[\w.\\:-]*/.exec(after)?.[0] ?? "";
      const qualified = value[1] === "level-type" && options[0]?.startsWith("minecraft:");
      const match = prefix.replace("\\:", ":");
      const filter =
        qualified && match && !match.includes(":") && !"minecraft".startsWith(match)
          ? `minecraft:${match}`
          : match;
      return select(
        pos - prefix.length,
        pos + tail.length,
        filter,
        options.map((label) => ({
          label,
          type: "enum",
          apply: (prefix + tail).includes("\\:") ? label.replace(":", "\\:") : label,
        })),
      );
    }
    const key = /^\s*([\w.-]*)$/.exec(before)?.[1];
    if (key === undefined || (!key && !explicit)) return null;
    const suffix = /^[\w.-]*/.exec(after)?.[0] ?? "";
    const delimiter = after.slice(suffix.length) === "" ? "=" : "";
    const present = existingKeys(state.doc, line.number);
    if (!present) return null;
    return select(
      pos - key.length,
      pos + suffix.length,
      key,
      keys
        .filter((name) => !present.has(name))
        .map((label) => ({
          label,
          type: "property",
          apply: label + delimiter,
          follow: !!delimiter && !!fields.get(label)?.length,
        })),
    );
  };
}
