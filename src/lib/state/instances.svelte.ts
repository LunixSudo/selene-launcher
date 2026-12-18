import {
  api,
  type CommandError,
  type ContentProgress,
  type ContentStage,
  type CrashReport,
  type DiscordPresence,
  type ImportResult,
  type Instance,
  isCommandError,
  type LaunchProgress,
  type LoaderVersion,
  type ManualDownload,
  type Source,
} from "#lib/api.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { LOADER_NAMES } from "#lib/loaders.ts";
import { notify } from "#lib/notify.ts";
import { goto } from "$app/navigation";
import { signInToPlay } from "./accounts.svelte";
import { settings } from "./settings.svelte";

export type LaunchState =
  | { status: "preparing"; stage: LaunchProgress["stage"] | null; percent: number }
  | { status: "running"; since: number; stopping?: boolean }
  | { status: "failed"; error: CommandError };

/** An add-on download of an instance: an import, an install or an update. */
export interface ContentTask {
  stage: ContentStage;
  filesDone: number;
  filesTotal: number;
  percent: number;
}

const UNKNOWN_ERROR: CommandError = { kind: "core", message: "unknown error" };

export const library = $state({
  instances: [] as Instance[],
  loaded: false,
  loadError: null as CommandError | null,
  importing: 0,
  importError: null as CommandError | null,
  importManual: [] as ManualDownload[],
  packErrors: {} as Record<string, CommandError>,
  updatingPacks: {} as Record<string, boolean>,
  launches: {} as Record<string, LaunchState>,
  tasks: {} as Record<string, ContentTask>,
  crashes: {} as Record<string, CrashReport>,
});

let listing: Promise<void> | undefined;
let listChanged = false;

/** Navigation and background preparation can request the same list during startup. */
export function loadInstances(): Promise<void> {
  listing ??= readInstances();
  return listing;
}

export function refreshInstances() {
  listChanged = true;
  return loadInstances();
}

async function readInstances() {
  // All callers wait for a fresh snapshot if the library changes during a read.
  do {
    listChanged = false;
    try {
      const instances = await api.instances();
      if (listChanged) continue;
      library.instances = instances;
      library.loadError = null;
    } catch (err) {
      if (!listChanged) library.loadError = isCommandError(err) ? err : UNKNOWN_ERROR;
    }
  } while (listChanged);
  listing = undefined;
  library.loaded = true;
}

export async function duplicateInstance(id: string, name: string) {
  const copy = await api.duplicateInstance(id, name);
  listChanged = true;
  library.instances = [...library.instances, copy];
}

export async function createInstance(
  name: string,
  version: string,
  loader: LoaderVersion | null,
): Promise<Instance> {
  const instance = await api.createInstance(name, version, loader);
  listChanged = true;
  library.instances = [instance, ...library.instances];
  prepare(instance.id);
  return instance;
}

/** Background downloads of new instances, which a start has to wait for. */
const preparing = new Map<string, Promise<void>>();

/** Downloads the instance's game right away, so the first start is quick. */
export function prepare(id: string) {
  if (starting.has(id) || library.launches[id]?.status === "running" || pendingPack(id)) return;
  const task: Promise<void> = api
    .prepareInstance(id)
    // A failed download is retried, and reported, when the instance starts.
    .catch(() => {})
    .finally(() => {
      // A newer download may have taken over after this one was cancelled.
      if (preparing.get(id) !== task) {
        return;
      }
      preparing.delete(id);
      if (library.launches[id]?.status === "preparing") {
        delete library.launches[id];
      }
    });
  preparing.set(id, task);
}

/** Instances the player pressed Play on, as opposed to downloads of their own. */
const starting = new Set<string>();
/** Errors a start fixes by signing in. */
const SIGN_IN_KINDS = new Set<CommandError["kind"]>(["notSignedIn", "sessionExpired"]);

function pendingPack(id: string) {
  return library.instances.find((instance) => instance.id === id)?.pack?.installing;
}

/** Downloads the games of all instances one after another, at startup and after signing in. */
export async function prepareAll() {
  if (!library.loaded) {
    await loadInstances();
  }
  for (const instance of [...library.instances]) {
    const { id, pack } = instance;
    if (pack?.installing) {
      // Retry automatically once per session. A failed retry waits for the player.
      if (!library.packErrors[id]) void resumePack(instance);
      continue;
    }
    if (!preparing.has(id) && !library.launches[id] && !library.tasks[id]) {
      prepare(id);
      await preparing.get(id);
    }
  }
}

/** Resume only the release recorded on disk, even if the catalog has changed. */
export async function resumePack(instance: Instance) {
  const version = instance.pack?.installing;
  if (!version || library.tasks[instance.id] || pendingPack(instance.id) !== version) return;
  try {
    await updatePack(instance, version);
  } catch {
    // updatePack records the error on the affected instance.
  }
}

export async function updatePack(
  instance: Instance,
  version: string,
): Promise<ImportResult | null> {
  const { id, createdAt, pack } = instance;
  const current = () =>
    library.instances.find((item) => item.id === id && item.createdAt === createdAt);
  const sameTarget = () => {
    const saved = current()?.pack;
    return (
      saved &&
      saved.projectId === pack?.projectId &&
      saved.source === pack.source &&
      saved.versionId === pack.versionId &&
      (!saved.installing || saved.installing === version)
    );
  };
  if (library.updatingPacks[id] || !sameTarget()) return null;

  library.updatingPacks[id] = true;
  if (library.importError?.instanceId === id) library.importError = null;
  delete library.packErrors[id];
  try {
    const result = await api.updateModpack(id, version);
    if (!sameTarget()) return null;
    replaceInstance(result.instance);
    if (result.manual.length) {
      const downloads = [...library.importManual, ...result.manual];
      library.importManual = [...new Map(downloads.map((item) => [item.url, item])).values()];
    }
    if (result.modsLeftBehind) void notify(instance.name, t("modpacks.modsLeftBehind"));
    prepare(id);
    return result;
  } catch (error) {
    // A failed update can have written its marker before the first file arrived.
    if (!pack?.installing) await refreshInstances();
    if (isCommandError(error) && error.kind === "cancelled") return null;
    if (!sameTarget()) return null;
    if (current()?.pack?.installing === version) {
      library.packErrors[id] = isCommandError(error) ? error : UNKNOWN_ERROR;
    }
    throw error;
  } finally {
    delete library.updatingPacks[id];
  }
}

export function isPreparing(id: string): boolean {
  return preparing.has(id);
}

const pendingUpdate: ContentTask = { stage: "updating", filesDone: 0, filesTotal: 0, percent: 0 };

function downloadFor(id: string) {
  const task = library.tasks[id];
  if (task) return task;
  if (library.updatingPacks[id]) return pendingUpdate;
  const launch = library.launches[id];
  return launch?.status === "preparing" ? launch : null;
}

// Keep the membership of the queue independent of its changing file counts and percentages.
const downloading = $derived(library.instances.filter(({ id }) => downloadFor(id)));

export function downloadItems() {
  return downloading.flatMap((instance) => {
    const busy = activity(instance.id);
    return busy ? [{ instance, busy }] : [];
  });
}

/**
 * What the instance's Play button says while something downloads, and how far it got. A
 * download of its own leaves Play pressable, since a start takes it over at full speed.
 */
export function activity(
  id: string,
): { label: string; percent: number; background: boolean } | null {
  const task = downloadFor(id);
  if (!task) return null;
  if ("filesTotal" in task) {
    const label =
      task.filesTotal > 0
        ? t(`launch.${task.stage}Count`, { done: task.filesDone, total: task.filesTotal })
        : t(`launch.${task.stage}`);
    return { label, percent: task.percent, background: false };
  }
  const { stage, percent } = task;
  if (preparing.has(id) && !starting.has(id)) {
    const label = percent > 0 ? `${t("instances.play")} · ${percent}%` : t("instances.play");
    return { label, percent, background: true };
  }
  // Checking files already on disk can take a while without moving the progress bar.
  let label: string;
  if (stage === "mods") label = t("launch.mods");
  else if (stage && percent > 0) label = t(`launch.${stage}`, { percent });
  else label = t(starting.has(id) ? "launch.starting" : "launch.preparing");
  return { label, percent, background: false };
}

export function importPack(path: string): Promise<Instance | null> {
  return runImport(() => api.importPack(path));
}

export function installModpack(
  source: Source,
  projectId: string,
  versionId: string | null,
  title: string,
): Promise<Instance | null> {
  return runImport(() => api.installModpack(source, projectId, versionId, title));
}

async function runImport(task: () => Promise<ImportResult>): Promise<Instance | null> {
  library.importing++;
  library.importError = null;
  library.importManual = [];
  try {
    const result = await task();
    delete library.launches[result.instance.id];
    replaceInstance(result.instance);
    prepare(result.instance.id);
    library.importManual = result.manual;
    const { id, name } = result.instance;
    void notify(t("notify.imported"), t("notify.importedBody", { name }), {
      label: t("instances.open"),
      run: () => goto(`/instance/${id}`),
    });
    return result.instance;
  } catch (error) {
    // Deleting the instance while it imports cancels the import; that is no error.
    if (!isCommandError(error) || error.kind !== "cancelled") {
      library.importError = isCommandError(error) ? error : UNKNOWN_ERROR;
      if (library.importError.instanceId) {
        library.packErrors[library.importError.instanceId] = library.importError;
      }
    }
    return null;
  } finally {
    library.importing--;
    // Reread from disk: the list on screen may have been loaded while the import was running.
    await refreshInstances();
  }
}

export function patchInstance(
  id: string,
  changes: Partial<Pick<Instance, "autoJavaArgs" | "javaArgs" | "javaPath" | "maxMemoryMb">>,
) {
  const instance = library.instances.find((item) => item.id === id);
  if (instance) replaceInstance({ ...instance, ...changes });
}

export function replaceInstance(updated: Instance) {
  listChanged = true;
  library.instances = library.instances.map((instance) =>
    instance.id === updated.id ? updated : instance,
  );
}

export async function deleteInstance(id: string) {
  await api.deleteInstance(id);
  listChanged = true;
  library.instances = library.instances.filter((instance) => instance.id !== id);
  delete library.launches[id];
  delete library.tasks[id];
  if (library.importError?.instanceId === id) library.importError = null;
  delete library.packErrors[id];
  delete settings.instanceBackdrops[id];
}

/** Starts the game in its menu, or joins the requested server or local world. */
export function play(
  id: string,
  server: string | null = null,
  world: string | null = null,
): Promise<void> {
  return start(id, server, world, true);
}

/** Without an account that can play, the sign-in opens and the game starts after it, once. */
async function start(id: string, server: string | null, world: string | null, maySignIn: boolean) {
  // Only a background download can be taken over. The launch command can resolve
  // just before game-started arrives, while the button still shows progress.
  const current = library.launches[id]?.status;
  if (
    library.tasks[id] ||
    library.updatingPacks[id] ||
    pendingPack(id) ||
    current === "running" ||
    starting.has(id)
  )
    return;
  if (current === "preparing" && !preparing.has(id)) return;
  preparing.delete(id);
  library.launches[id] = { status: "preparing", stage: null, percent: 0 };
  delete library.crashes[id];
  starting.add(id);
  let needsSignIn: CommandError | null = null;
  try {
    await api.launchInstance(id, server, world);
  } catch (error) {
    if (isCommandError(error) && error.kind === "cancelled") {
      delete library.launches[id];
    } else if (maySignIn && isCommandError(error) && SIGN_IN_KINDS.has(error.kind)) {
      delete library.launches[id];
      needsSignIn = error;
    } else {
      library.launches[id] = {
        status: "failed",
        error: isCommandError(error) ? error : UNKNOWN_ERROR,
      };
    }
  } finally {
    starting.delete(id);
  }
  if (needsSignIn && (await signInToPlay(needsSignIn))) {
    await start(id, server, world, false);
  }
}

/** Stops a start that is still downloading; the Play button comes back as it was. */
export async function cancelStart(id: string) {
  await api.cancelLaunch(id);
}

export function instanceName(id: string) {
  return library.instances.find((instance) => instance.id === id)?.name ?? id;
}

/** Asks the game to save and quit; the button says so until it has. */
export async function stop(id: string) {
  const launch = library.launches[id];
  if (launch?.status !== "running" || launch.stopping) return;
  launch.stopping = true;
  try {
    if (await api.stopInstance(id)) return;
    // The game may have exited or another window may already be stopping it.
    const current = (await api.runningGames()).find((game) => game.id === id);
    if (library.launches[id] !== launch) return;
    if (current) launch.stopping = current.stopping;
    else delete library.launches[id];
  } catch {
    if (library.launches[id] !== launch) return;
    launch.stopping = false;
    void notify(instanceName(id), t("instances.stopFailed"));
  }
}

/** What Discord shows under the launcher's name: the running instance, or nothing much. */
export function discordPresence(): DiscordPresence {
  for (const [id, launch] of Object.entries(library.launches)) {
    if (launch.status !== "running") continue;
    const instance = library.instances.find((instance) => instance.id === id);
    if (instance) {
      const loader = instance.loader ? ` · ${LOADER_NAMES[instance.loader.loader]}` : "";
      return {
        details: instance.name,
        state: `Minecraft ${instance.version}${loader}`,
        startedAt: Math.floor(launch.since / 1000),
      };
    }
  }
  return { details: t("discord.idle"), state: null, startedAt: null };
}

export function registerImport(instance: Instance) {
  const { id } = instance;
  if (!library.instances.some((entry) => entry.id === id)) {
    listChanged = true;
    library.instances = [instance, ...library.instances];
  }
  library.tasks[id] ??= { stage: "importing", filesDone: 0, filesTotal: 0, percent: 0 };
}

function percent({ bytesDone, bytesTotal }: LaunchProgress | ContentProgress) {
  if (bytesTotal <= 0) return 0;
  return Math.min(100, Math.floor((bytesDone * 100) / bytesTotal));
}

export function reportLaunch(progress: LaunchProgress) {
  const { instanceId: id, stage } = progress;
  if (!starting.has(id) && !preparing.has(id)) return;
  const launch = library.launches[id];
  if (launch?.status === "running") return;
  if (launch?.status === "preparing") {
    launch.stage = stage;
    launch.percent = percent(progress);
  } else {
    library.launches[id] = { status: "preparing", stage, percent: percent(progress) };
  }
}

export function reportContent(progress: ContentProgress) {
  const { instanceId: id, stage, filesDone, filesTotal } = progress;
  if (stage === null) {
    delete library.tasks[id];
    return;
  }
  const task = library.tasks[id];
  if (task) {
    task.stage = stage;
    task.filesDone = filesDone;
    task.filesTotal = filesTotal;
    task.percent = percent(progress);
  } else {
    library.tasks[id] = { stage, filesDone, filesTotal, percent: percent(progress) };
  }
}
