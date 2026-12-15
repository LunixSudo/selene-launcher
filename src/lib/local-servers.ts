import { invoke } from "@tauri-apps/api/core";

export type Engine = "vanilla" | "paper" | "fabric";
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
}
export interface Snapshot {
  phase: Phase;
  lines: string[];
  end: number;
}

export const engines = { vanilla: "Vanilla", paper: "Paper", fabric: "Fabric" } as const;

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
  install: (id: string, project: string) => invoke<void>("install_server_addon", { id, project }),
  enable: (id: string, name: string, enabled: boolean) =>
    invoke<void>("enable_server_addon", { id, name, enabled }),
};
