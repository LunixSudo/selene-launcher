import type { EditorState } from "@codemirror/state";
import type { EditorLanguage } from "#lib/editor-languages.ts";
import { local } from "#lib/local-servers.ts";
import { modsToml, yaml } from "./config.ts";
import { jsonFile } from "./data-pack.ts";
import { functions } from "./functions.ts";
import { programming } from "./programming.ts";
import { properties } from "./properties.ts";
import type { Source } from "./source.ts";

export interface Provider {
  complete: Source;
  hint?: (state: EditorState) => string | undefined;
  words?: boolean;
}

async function source(
  language: EditorLanguage,
  path: string,
  version?: string,
  serverId?: string,
): Promise<Provider> {
  if (language === "MCFunction") {
    const resources = serverId ? local.resources(serverId) : undefined;
    const { loadCommands } = await import("#lib/minecraft/commands.ts");
    return functions(await loadCommands(version), resources);
  }
  const name = path.split("/").at(-1) ?? "";
  if (language === "Properties" && name === "server.properties")
    return { complete: properties(version) };
  if (language === "YAML") return { complete: yaml(name) };
  if (language === "JSON") return { complete: await jsonFile(path, version, serverId) };
  if (language === "TOML" && (name === "mods.toml" || name === "neoforge.mods.toml"))
    return { complete: modsToml };
  const words = !["INI", "Properties", "TOML", "JSONC"].includes(language);
  return { complete: programming(language), words };
}

export async function loadProvider(
  language: EditorLanguage,
  path: string,
  version?: string,
  serverId?: string,
): Promise<Provider> {
  const provider = await source(
    language,
    path.replaceAll("\\", "/").toLowerCase(),
    version,
    serverId,
  );
  return {
    ...provider,
    complete(context) {
      const { state, pos } = context;
      if (state.readOnly || !state.selection.main.empty || state.selection.ranges.length > 1)
        return null;
      if (state.doc.lineAt(pos).length > 16384) return null;
      return provider.complete(context);
    },
  };
}
