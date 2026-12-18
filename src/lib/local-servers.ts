import { invoke } from "@tauri-apps/api/core";
import type { CatalogPage, Source } from "#lib/api.ts";

export type Engine = keyof typeof engines;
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

export interface Addon {
  name: string;
  enabled: boolean;
  sha1: string;
  fingerprint: number | null;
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
export interface Snapshot {
  phase: Phase;
  lines: string[];
  end: number;
}

export interface ServerBackup {
  id: string;
  timestamp: number;
  engine: Engine;
  version: string;
}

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
  create: (
    options: Pick<LocalServer, "name" | "engine" | "port" | "version" | "memoryMb"> & {
      acceptEula: boolean;
    },
  ) => invoke<LocalServer>("create_local_server", { options }),
  folder: (id: string) => invoke<void>("open_local_server", { id }),
  start: (id: string) => invoke<void>("start_local_server", { id }),
  command: (id: string, command: string) => invoke<void>("local_server_command", { id, command }),
  console: (id: string, after: number) => invoke<Snapshot>("local_server_console", { id, after }),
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
  install: (id: string, project: string, source: Source = "modrinth") =>
    invoke<string>("install_server_addon", { id, project, source }),
  enable: (id: string, file: Addon, enabled: boolean) =>
    invoke<void>("enable_server_addon", { id, file, enabled }),
};
