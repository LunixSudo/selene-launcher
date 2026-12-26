import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CatalogItem, CatalogPage, InstallPreview, LogSnapshot, Source } from "#lib/api.ts";

export type Engine = keyof typeof engines;
export type SuggestionBuild = readonly [Engine, string, string];
export type SuggestionAction = "install" | "enable";
export type Phase = "starting" | "running" | "stopping" | "stopped" | "failed";

export interface LocalServer {
  id: string;
  name: string;
  version: string;
  engine: Engine;
  build: string;
  port: number;
  memoryMb: number;
}

export interface ServerArchive {
  path: string;
  name: string;
  engine: Engine | null;
  version: string | null;
  size: number;
  modified: number | null;
}

export interface InstallProgress {
  stage: "engine" | "java" | "installer" | "libraries" | "loader" | "backup" | "import";
  bytesDone: number;
  bytesTotal: number;
  percent: number | null;
}

export interface Addon {
  name: string;
  enabled: boolean;
  sha1: string;
  fingerprint: number | null;
}

export interface DeclaredCommand {
  name: string;
  plugin: string | null;
  aliases: string[];
  usage: string[];
}

export interface CommandResources {
  registries: Record<string, string[]>;
  packs: Record<string, boolean | null>;
  parameters?: Record<string, string[]>;
}

export interface AddonMatch {
  sha1: string;
  source: Source;
  project: string;
  title: string;
  iconUrl: string | null;
  version: string;
  update: { id: string; label: string } | null;
}
type CommandForm = string | { usage: string } | { redirect: string };
export type ServerHelp = Readonly<Record<string, readonly CommandForm[]>>;

export interface Snapshot extends LogSnapshot {
  commandHelp?: ServerHelp;
  completionSession?: number | null;
  phase: Phase;
  players?: string[];
}

export type ServerUpdate = Pick<Snapshot, "phase" | "end" | "completionSession"> & { id: string };

export type ServerBackup = {
  id: string;
  timestamp: number;
  manual: boolean;
} & ({ engine: Engine; version: string } | { engine: null; version: null });

export const engines = {
  vanilla: "Vanilla",
  paper: "Paper",
  purpur: "Purpur",
  fabric: "Fabric",
  quilt: "Quilt",
  forge: "Forge",
  neoforge: "NeoForge",
} as const;

export function supportsPlugins(engine: Engine) {
  return engine === "paper" || engine === "purpur";
}

const versionLists = new Map<Engine, { request: Promise<string[]>; expires: number }>();

function serverVersions(engine: Engine): Promise<string[]> {
  const cached = versionLists.get(engine);
  if (cached && Date.now() < cached.expires) return cached.request;

  const request = invoke<string[]>("local_server_versions", { engine }).then(
    (versions) => {
      if (versions.length) {
        versionLists.set(engine, { request, expires: Date.now() + 5 * 60_000 });
      } else {
        versionLists.delete(engine);
      }
      return versions;
    },
    (error) => {
      versionLists.delete(engine);
      throw error;
    },
  );
  versionLists.set(engine, { request, expires: Infinity });
  return request;
}

export const local = {
  changeChoices: (id: string, engine: Engine) =>
    invoke<{ versions: string[]; older: string[] }>("server_change_choices", { id, engine }),
  change: (server: LocalServer, engine: Engine, version: string, clean: boolean) =>
    invoke<LocalServer>("change_local_server", {
      target: {
        id: server.id,
        fromEngine: server.engine,
        fromVersion: server.version,
        engine,
        version,
        clean,
      },
    }),
  createBackup: (id: string) => invoke<void>("create_server_snapshot", { id }),
  deleteBackup: (id: string, snapshot: string) =>
    invoke<void>("delete_server_snapshot", { id, snapshot }),
  backups: (id: string) => invoke<ServerBackup[]>("server_snapshots", { id }),
  restore: (id: string, snapshot: string) =>
    invoke<LocalServer>("restore_server_snapshot", { id, snapshot }),
  list: () => invoke<LocalServer[]>("local_servers"),
  remove: (id: string) => invoke<void>("delete_local_server", { id }),
  memoryLimit: () => invoke<number>("server_memory_limit"),
  configure: (id: string, name: string, port: number, memoryMb: number) =>
    invoke<LocalServer>("configure_local_server", { id, name, port, memoryMb }),
  versions: serverVersions,
  paperBuilds: (manual = false) => invoke<SuggestionBuild[]>("paper_completion_builds", { manual }),
  installPaper: (id: string, expected: SuggestionBuild, action: SuggestionAction) =>
    invoke<void>("install_paper_completions", { id, expected, action }),
  inspectArchive: (path: string) =>
    invoke<ServerArchive | null>("inspect_server_archive", { path }),
  create: (
    options: Pick<LocalServer, "name" | "engine" | "port" | "version" | "memoryMb"> & {
      acceptEula: boolean;
      paperCompletions?: boolean;
      archive?: ServerArchive;
    },
  ) => invoke<LocalServer>("create_local_server", { options }),
  folder: (id: string) => invoke<void>("open_local_server", { id }),
  start: (id: string) => invoke<void>("start_local_server", { id }),
  command: (id: string, command: string) => invoke<void>("local_server_command", { id, command }),
  suggest: (id: string, session: number, prefix: string) =>
    invoke<string[]>("local_server_suggestions", { id, session, prefix }),
  observeConsole: (changed: (update: ServerUpdate) => void) =>
    listen<ServerUpdate>("server-output", ({ payload }) => changed(payload)),
  console: (id: string, after: number) => invoke<Snapshot>("local_server_console", { id, after }),
  commands: (id: string) => invoke<DeclaredCommand[]>("local_server_commands", { id }),
  resources: (id: string) =>
    invoke<CommandResources>("local_server_resources", { id }).catch(() => undefined),
  addons: (id: string) => invoke<Addon[]>("local_server_addons", { id }),
  inspect: (id: string, files: Addon[]) =>
    invoke<{ matches: AddonMatch[]; failed: Source[] }>("inspect_server_addons", { id, files }),
  removeAddon: (id: string, file: Addon) => invoke<void>("remove_server_addon", { id, file }),
  updateAddon: (id: string, file: Addon, match: AddonMatch) =>
    invoke<string>("update_server_addon", {
      id,
      update: { file, project: match.project, source: match.source, release: match.update?.id },
    }),
  searchAddons: (
    id: string,
    source: Source,
    query: string,
    page: number,
    preview?: "paper" | "fabric",
  ) => invoke<CatalogPage>("search_server_addons", { id, source, query, page, preview }),
  previewAddon: (id: string, project: CatalogItem, queuedFiles: Addon[] | null) =>
    invoke<InstallPreview>("preview_server_addon", { id, project, queuedFiles }),
  install: (id: string, project: string, source: Source = "modrinth", ticket?: number) =>
    invoke<string | null>("install_server_addon", { id, project, source, ticket }),
  enable: (id: string, file: Addon, enabled: boolean) =>
    invoke<void>("enable_server_addon", { id, file, enabled }),
};
