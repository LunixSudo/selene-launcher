import { listen } from "@tauri-apps/api/event";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type LocalServer, local } from "#lib/local-servers.ts";

type Stage = "engineStage" | "javaStage" | "fabricStage" | "loaderStage" | "backupStage";

export const serverLibrary = $state({
  servers: [] as LocalServer[],
  installing: null as { name: string; stage: Stage; id?: string } | null,
  installError: "",
});

let revision = 0;
let request = 0;

export function rememberServer(server: LocalServer) {
  revision++;
  const index = serverLibrary.servers.findIndex((item) => item.id === server.id);
  if (index < 0) serverLibrary.servers.push(server);
  else serverLibrary.servers[index] = server;
}

export async function removeServer(id: string) {
  await local.remove(id);
  revision++;
  serverLibrary.servers = serverLibrary.servers.filter((server) => server.id !== id);
}

export async function reloadServers(): Promise<void> {
  const sequence = ++request;
  const start = revision;
  const result = await local.list();
  if (sequence !== request) return;
  // An installation may finish while the directory is being read.
  if (revision !== start) return reloadServers();
  serverLibrary.servers = result;
}

export function installServer(options: Parameters<typeof local.create>[0]) {
  return runInstallation(options.name, () => local.create(options));
}

export function changeServer(...args: Parameters<typeof local.change>) {
  return runInstallation(args[0].name, () => local.change(...args), args[0].id);
}

async function runInstallation(name: string, task: () => Promise<LocalServer>, id?: string) {
  if (serverLibrary.installing) return;
  serverLibrary.installError = "";
  serverLibrary.installing = { name, stage: "engineStage", id };
  const stopListening = await listen<string>("local-server-install-stage", ({ payload }) => {
    if (
      serverLibrary.installing &&
      (payload === "engine" ||
        payload === "java" ||
        payload === "fabric" ||
        payload === "loader" ||
        payload === "backup")
    ) {
      serverLibrary.installing.stage = `${payload}Stage`;
    }
  }).catch(() => undefined);
  try {
    rememberServer(await task());
  } catch (error) {
    serverLibrary.installError = serverError(error);
  } finally {
    try {
      await stopListening?.();
    } finally {
      serverLibrary.installing = null;
    }
  }
}
