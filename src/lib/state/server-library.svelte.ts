import { listen } from "@tauri-apps/api/event";
import { serverError } from "#lib/i18n/local-servers.ts";
import {
  type InstallProgress,
  type LocalServer,
  local,
  type ServerArchive,
} from "#lib/local-servers.ts";
import { rememberAutomaticPaper, savePendingPaper } from "#lib/server-suggestions.ts";

export type NewServer = Pick<LocalServer, "name" | "engine" | "version" | "port" | "memoryMb"> & {
  archive?: ServerArchive;
  paperCompletions?: boolean;
};
type Installation = NewServer | Pick<LocalServer, "id" | "name" | "engine" | "version">;
export type ActiveInstall = Pick<LocalServer, "name" | "engine" | "version"> & {
  id?: string;
  progress: InstallProgress;
};

export function installHref(draft: Installation | ActiveInstall) {
  return "id" in draft && draft.id ? `/servers?server=${encodeURIComponent(draft.id)}` : "/servers";
}

export const serverLibrary = $state({
  servers: [] as LocalServer[],
  installing: null as ActiveInstall | null,
  failure: null as { draft: Installation; message: string } | null,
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
  rememberAutomaticPaper(id, false);
  savePendingPaper(id);
  revision++;
  setServers(serverLibrary.servers.filter((server) => server.id !== id));
}

function setServers(servers: LocalServer[]) {
  serverLibrary.servers = servers;
  const draft = serverLibrary.failure?.draft;
  if (draft && "id" in draft && !servers.some((server) => server.id === draft.id))
    serverLibrary.failure = null;
}

export async function reloadServers(): Promise<void> {
  const sequence = ++request;
  const start = revision;
  const result = await local.list();
  if (sequence !== request) return;
  // An installation may finish while the directory is being read.
  if (revision !== start) return reloadServers();
  setServers(result);
}

export function installServer(options: Parameters<typeof local.create>[0]) {
  const { name, engine, version, port, memoryMb, archive, paperCompletions } = options;
  return runInstallation({ name, engine, version, port, memoryMb, archive, paperCompletions }, () =>
    local.create(options),
  );
}

export function changeServer(...args: Parameters<typeof local.change>) {
  const [{ id, name }, engine, version] = args;
  return runInstallation({ id, name, engine, version }, async () => {
    const server = await local.change(...args);
    savePendingPaper(id);
    rememberAutomaticPaper(id, false);
    return server;
  });
}

async function runInstallation(draft: Installation, task: () => Promise<LocalServer>) {
  if (serverLibrary.installing) return;
  serverLibrary.failure = null;
  const id = "id" in draft ? draft.id : undefined;
  const { name, engine, version } = draft;
  serverLibrary.installing = {
    name,
    engine,
    version,
    id,
    progress: { stage: "engine", bytesDone: 0, bytesTotal: 0, percent: null },
  };
  const installation = serverLibrary.installing;
  const stopListening = await listen<InstallProgress>(
    "local-server-install-stage",
    ({ payload }) => {
      if (serverLibrary.installing === installation) installation.progress = payload;
    },
  ).catch(() => undefined);
  try {
    rememberServer(await task());
  } catch (error) {
    serverLibrary.failure = { draft, message: serverError(error) };
  } finally {
    serverLibrary.installing = null;
    try {
      await stopListening?.();
    } catch {
      // The window may have closed while the installer was running.
    }
  }
}
