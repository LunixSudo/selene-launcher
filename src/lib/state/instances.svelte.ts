import { ask } from "@tauri-apps/plugin-dialog";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
import {
  api,
  type CommandError,
  type ContentProgress,
  type ContentStage,
  type CrashReport,
  type DiscordPresence,
  type ImportResult,
  type Instance,
  type InstanceRef,
  isCommandError,
  type LaunchProgress,
  type LoaderVersion,
  type ManualDownload,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { LOADER_NAMES } from "#lib/loaders.ts";
import { notify } from "#lib/notify.ts";
import { session, signInToPlay } from "./accounts.svelte";
import { ExternalImports } from "./external-imports.svelte.ts";
import { PackImports } from "./pack-imports.svelte.ts";
import { settings } from "./settings.svelte";

export type LaunchState =
  | {
      status: "preparing";
      stage: LaunchProgress["stage"] | null;
      percent: number;
      transfer?: LaunchProgress["transfer"];
      cancelling?: boolean;
      cancelQueuedPlay?: boolean;
      askingFixer?: boolean;
    }
  | { status: "running"; since: number; stopping?: boolean }
  | {
      status: "failed";
      error: CommandError;
      server: string | null;
      world: string | null;
      background?: true;
    };

export interface ContentTask {
  stage: ContentStage | "copying";
  filesDone: number;
  filesTotal: number;
  percent: number;
}

const UNKNOWN_ERROR: CommandError = { kind: "core", message: "unknown error" };

class InstanceLibrary {
  instances = $state.raw<Instance[]>([]);
  byId = $derived(new Map(this.instances.map((item) => [item.id, item])));
  loaded = $state(false);
  loading = $state(false);
  loadError = $state<CommandError | null>(null);
  readonly imports = new PackImports(addToLibrary, refreshInstances);
  readonly external = new ExternalImports((instance) => addCreated(instance, "first"));
  readonly #manual = new SvelteMap<string, { createdAt: string; files: ManualDownload[] }>();
  readonly manualPacks = $derived.by(() => {
    const groups = [];
    for (const [id, { createdAt, files }] of this.#manual) {
      const instance = this.byId.get(id);
      if (instance?.createdAt === createdAt) groups.push({ instance, files });
    }
    return groups;
  });
  readonly packErrors = this.imports.byInstance;
  readonly catalogInstalls = new SvelteSet<string>();
  readonly updatingPacks = new SvelteMap<string, InstanceRef>();
  readonly launches = new SvelteMap<string, LaunchState>();
  readonly tasks = new SvelteMap<string, ContentTask>();
  readonly crashes = new SvelteMap<string, CrashReport>();

  setDownloads({ id, createdAt }: Instance, files: ManualDownload[]) {
    if (!files.length) {
      this.#manual.delete(id);
      return;
    }
    const unique = new Map(files.map((file) => [file.url, file]));
    this.#manual.set(id, { createdAt, files: [...unique.values()] });
  }

  dismissDownloads({ id, createdAt }: InstanceRef) {
    if (this.#manual.get(id)?.createdAt === createdAt) this.#manual.delete(id);
  }

  setLaunch(id: string, value: LaunchState) {
    const launch = $state(value);
    this.launches.set(id, launch);
  }

  setTask(id: string, value: ContentTask) {
    const task = $state(value);
    this.tasks.set(id, task);
    return task;
  }
}

export const library = new InstanceLibrary();

let listing: Promise<void> | undefined;
let listChanged = false;

/** Navigation and background preparation can both request this list at startup. */
export function loadInstances(): Promise<void> {
  listing ??= readInstances();
  return listing;
}

export function refreshInstances() {
  listChanged = true;
  return loadInstances();
}

async function readInstances() {
  library.loading = true;
  // If the library changes mid-read, every caller waits for a fresh snapshot.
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
  library.loading = false;
}

function addCreated(instance: Instance, position: "first" | "last") {
  const current = library.instances.find((item) => item.id === instance.id);
  if (current && current.createdAt !== instance.createdAt) {
    throw { kind: "unknownInstance", message: "Instance was replaced" } satisfies CommandError;
  }
  // A refresh can see the new folder before the create command returns.
  const saved = current ?? instance;
  const others = current
    ? library.instances.filter((item) => item.id !== saved.id)
    : library.instances;
  listChanged = true;
  library.instances = position === "first" ? [saved, ...others] : [...others, saved];
  return saved;
}

export async function duplicateInstance(source: InstanceRef, name: string) {
  const { id, createdAt } = source;
  if (filesBusy(id)) return;
  const downloading = isPreparing(id);
  const task = library.setTask(id, { stage: "copying", filesDone: 0, filesTotal: 0, percent: 0 });
  try {
    addCreated(await api.duplicateInstance(source, name), "last");
  } finally {
    if (library.tasks.get(id) === task) {
      library.tasks.delete(id);
      if (downloading && library.byId.get(id)?.createdAt === createdAt) prepare(id);
    }
  }
}

export async function createInstance(
  name: string,
  version: string,
  loader: LoaderVersion | null,
  modrinthMods: readonly string[] = [],
): Promise<Instance> {
  const instance = addCreated(await api.createInstance(name, version, loader), "first");
  if (modrinthMods.length) void installStarterMods(instance, modrinthMods);
  else prepare(instance.id);
  return instance;
}

async function installStarterMods({ id, name, createdAt }: Instance, mods: readonly string[]) {
  const task = library.setTask(id, {
    stage: "installing",
    filesDone: 0,
    filesTotal: 0,
    percent: 0,
  });
  const items = mods.map((project) => ({ source: "modrinth" as const, id: project }));
  try {
    await api.installContent(id, "mod", null, items);
  } catch (error) {
    if (library.byId.get(id)?.createdAt !== createdAt) return;
    const none = isCommandError(error) && error.kind === "noCompatibleVersion";
    void notify({
      kind: none ? "info" : "error",
      title: name,
      body: none ? t("welcome.noFpsMods") : describeError(error),
    });
  } finally {
    if (library.tasks.get(id) === task) library.tasks.delete(id);
  }
  // Installing mods would cancel a game download started before this edit.
  if (library.byId.get(id)?.createdAt === createdAt && !library.tasks.has(id)) prepare(id);
}

/** Launching a new instance waits for its background download to finish. */
const preparing = new SvelteMap<string, Promise<boolean>>();

/** Download the game files now to speed up the first launch. */
export function prepare(id: string, { startup = false } = {}) {
  if (starting.has(id) || library.launches.get(id)?.status === "running" || pendingPack(id)) return;
  const createdAt = library.byId.get(id)?.createdAt;
  const current = () => preparing.get(id) === task && library.byId.get(id)?.createdAt === createdAt;
  let delay: ReturnType<typeof setTimeout> | undefined;
  const task: Promise<boolean> = api
    .prepareInstance(id)
    .then(() => current())
    .catch((cause: unknown) => {
      if (!current()) return false;
      const error = isCommandError(cause) ? cause : UNKNOWN_ERROR;
      if (error.kind === "cancelled") return false;
      library.setLaunch(id, {
        status: "failed",
        error,
        server: null,
        world: null,
        background: true,
      });
      return false;
    })
    .finally(() => {
      clearTimeout(delay);
      // A newer download may have taken over after this one was cancelled.
      if (preparing.get(id) !== task) return;
      preparing.delete(id);
      if (library.launches.get(id)?.status === "preparing") {
        library.launches.delete(id);
      }
    });
  preparing.set(id, task);
  const show = () => library.setLaunch(id, { status: "preparing", stage: null, percent: 0 });
  if (startup) {
    // A startup check can finish using local files before it reports progress.
    delay = setTimeout(() => {
      if (current() && !library.launches.has(id)) show();
    }, 350);
  } else {
    show();
  }
  return task;
}

/** Track instances the player asked to launch. Exclude background downloads. */
const starting = new SvelteSet<string>();
/** Launch errors that signing in can resolve. */
const SIGN_IN_KINDS = new Set<CommandError["kind"]>(["notSignedIn", "sessionExpired"]);

function pendingPack(id: string) {
  return library.byId.get(id)?.pack?.installing;
}

/** Download each instance's game files in sequence at startup and after sign-in. */
export async function prepareAll() {
  if (!library.loaded) {
    await loadInstances();
  }
  for (const { id, createdAt } of library.instances) {
    const instance = library.byId.get(id);
    if (!instance || instance.createdAt !== createdAt) continue;
    const { pack } = instance;
    if (pack?.installing) {
      // Retry automatically once per session. After that, wait for a manual retry.
      if (!library.packErrors.has(id)) void resumePack(instance);
      continue;
    }
    if (!preparing.has(id) && !library.launches.has(id) && !filesBusy(id)) {
      await prepare(id, { startup: true });
    }
  }
}

/** Resume only the release saved on disk, even if the catalog has changed. */
export async function resumePack(instance: Instance) {
  const version = instance.pack?.installing;
  if (!version || library.tasks.get(instance.id) || pendingPack(instance.id) !== version) return;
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
  const current = () => {
    const item = library.byId.get(id);
    return item?.createdAt === createdAt ? item : undefined;
  };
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
  if (library.updatingPacks.has(id) || !sameTarget()) return null;

  library.updatingPacks.set(id, instance);
  library.imports.clearInstance(id);
  try {
    const result = await api.updateModpack(instance, version);
    if (!sameTarget() || !applyPack(result.instance)) return null;
    library.setDownloads(result.instance, result.manual);
    if (result.modsLeftBehind) {
      void notify({ kind: "info", title: instance.name, body: t("modpacks.modsLeftBehind") });
    }
    prepare(id);
    return result;
  } catch (error) {
    // The final write can fail after the target version is already on disk.
    if (!pack?.installing) await refreshInstances();
    if (isCommandError(error) && error.kind === "cancelled") return null;
    if (!sameTarget()) return null;
    if (current()?.pack?.installing === version) {
      library.packErrors.set(id, isCommandError(error) ? error : UNKNOWN_ERROR);
    }
    throw error;
  } finally {
    if (library.updatingPacks.get(id) === instance) library.updatingPacks.delete(id);
  }
}

/** Only the catalog running this transfer can queue work behind it. */
export function filesBusy(id: string, queueBehindInstall?: boolean) {
  if (queueBehindInstall === undefined && library.catalogInstalls.has(id)) return true;
  const status = library.launches.get(id)?.status;
  return (
    status === "running" ||
    starting.has(id) ||
    (status === "preparing" && !preparing.has(id)) ||
    !!pendingPack(id) ||
    library.updatingPacks.has(id) ||
    (library.tasks.has(id) &&
      !(queueBehindInstall && library.tasks.get(id)?.stage === "installing"))
  );
}

export function isPreparing(id: string): boolean {
  return preparing.has(id);
}

const pendingUpdate: ContentTask = { stage: "updating", filesDone: 0, filesTotal: 0, percent: 0 };

function downloadFor(id: string) {
  const task = library.tasks.get(id);
  if (task) return task;
  if (library.updatingPacks.has(id)) return pendingUpdate;
  const launch = library.launches.get(id);
  return launch?.status === "preparing" ? launch : null;
}

// Keep queue membership stable as file counts and percentages change.
const downloading = $derived.by(() => {
  const active = new Set([...library.tasks.keys(), ...library.updatingPacks.keys()]);
  for (const [id, launch] of library.launches) {
    if (launch.status === "preparing") active.add(id);
  }
  return Array.from(active);
});

export function downloadItems() {
  return downloading.flatMap((id) => {
    const instance = library.byId.get(id);
    const busy = activity(id);
    return instance && busy ? [{ instance, busy }] : [];
  });
}

export function downloadFailures() {
  const failures = [];
  for (const [id, launch] of library.launches) {
    if (launch.status !== "failed" || !launch.background) continue;
    const instance = library.byId.get(id);
    if (instance) failures.push({ instance, error: launch.error });
  }
  return failures;
}

export interface LaunchActivity {
  label: string;
  component?: string;
  percent: number;
  background: boolean;
  transfer?: LaunchProgress["transfer"];
  count?: string;
}

export function activity(id: string): LaunchActivity | null {
  const task = downloadFor(id);
  if (!task) return null;
  if ("filesTotal" in task) {
    if (task.stage === "copying") {
      return { label: t("launch.copying"), percent: 0, background: false };
    }
    const label =
      task.filesTotal > 0
        ? t(`launch.${task.stage}Count`, { done: task.filesDone, total: task.filesTotal })
        : t(`launch.${task.stage}`);
    return { label, percent: task.percent, background: false };
  }
  const { stage, percent, transfer } = task;
  const background = preparing.has(id) && !starting.has(id);
  if (!stage) {
    const label = t(starting.has(id) ? "launch.starting" : "launch.preparing");
    return { label, percent, background };
  }
  if (stage === "mods") return { label: t("launch.mods"), percent, background };
  if (transfer && transfer.filesTotal > 0) {
    const { filesDone: done, filesTotal: total, bytesTotal } = transfer;
    if (done === total) {
      return { label: t("launch.finishing"), percent: 0, background };
    }
    const count = bytesTotal ? undefined : `${done}/${total}`;
    const label = count
      ? t(stage === "java" ? "launch.javaCount" : "launch.filesCount", { done, total })
      : t(`launch.${stage}`, { percent });
    const component = stage === "java" ? "Java" : count ? t("launch.fileLabel") : "Minecraft";
    return { label, component, count, percent, background, transfer };
  }
  const label = t(`launch.${stage}`, { percent });
  if (background) return { label, percent, background };
  const loader = library.byId.get(id)?.loader;
  const component =
    stage === "java"
      ? "Java"
      : stage === "loader" && loader
        ? LOADER_NAMES[loader.loader]
        : "Minecraft";
  return { label, component, percent, background };
}

function addToLibrary({ instance, manual }: ImportResult) {
  const { id, createdAt } = instance;
  const current = library.byId.get(id);
  if (current && current.createdAt !== createdAt) return false;
  library.launches.delete(id);
  if (current) applyPack(instance);
  else {
    listChanged = true;
    library.instances = [instance, ...library.instances];
  }
  library.setDownloads(instance, manual);
  prepare(id);
  return true;
}

function applyPack({ id, createdAt, version, loader, pack }: Instance) {
  return patchInstance({ id, createdAt }, { version, loader, pack });
}

export function patchInstance(
  { id, createdAt }: InstanceRef,
  changes: Partial<Omit<Instance, keyof InstanceRef>>,
) {
  const current = library.byId.get(id);
  if (!current || current.createdAt !== createdAt) return false;
  listChanged = true;
  library.instances = library.instances.map((item) =>
    item === current ? { ...current, ...changes } : item,
  );
  return true;
}

export async function deleteInstance({ id, createdAt }: InstanceRef) {
  await api.deleteInstance(id, createdAt);
  listChanged = true;
  if (library.instances.some((item) => item.id === id && item.createdAt !== createdAt)) return;
  library.instances = library.instances.filter((instance) => instance.id !== id);
  preparing.delete(id);
  library.launches.delete(id);
  library.tasks.delete(id);
  library.crashes.delete(id);
  library.updatingPacks.delete(id);
  library.imports.clearInstance(id);
  library.dismissDownloads({ id, createdAt });
  delete settings.instanceBackdrops[id];
  if (settings.pinned.includes(id)) settings.pinned = settings.pinned.filter((pin) => pin !== id);
}

/** Open the main menu, join the requested server or load the requested local world. */
export function play(
  id: string,
  server: string | null = null,
  world: string | null = null,
): Promise<void> {
  return start(id, server, world, true);
}

/** If no account can play, prompt for sign-in and retry the launch once. */
async function start(id: string, server: string | null, world: string | null, maySignIn: boolean) {
  // Only a background download can be reused. The launch command can finish
  // before game-started arrives, while the button still shows progress.
  const target = library.byId.get(id);
  if (filesBusy(id)) return;
  const player = session.active;
  const current = library.launches.get(id);
  if (current?.status === "preparing" && current.cancelling) return;
  const pending =
    current?.status === "preparing" && current.transfer ? preparing.get(id) : undefined;
  starting.add(id);
  let needsSignIn: CommandError | null = null;
  try {
    if (pending) {
      // Reuse the transfer to keep active file downloads and their verified progress.
      const ready = await pending;
      if (current?.status === "preparing" && current.cancelQueuedPlay) return;
      if (session.active !== player || library.byId.get(id)?.createdAt !== target?.createdAt)
        return;
      if (!ready) {
        const failed = library.launches.get(id);
        if (failed?.status === "failed" && failed.background) {
          library.setLaunch(id, { status: "failed", error: failed.error, server, world });
        }
        return;
      }
    }
    preparing.delete(id);
    library.setLaunch(id, { status: "preparing", stage: null, percent: 0 });
    library.crashes.delete(id);
    const launch = library.launches.get(id);
    try {
      await api.launchInstance(id, server, world);
    } catch (error) {
      if (
        !isCommandError(error) ||
        error.kind !== "legacyJavaFixer" ||
        (error.instanceId !== undefined && error.instanceId !== id) ||
        target?.version !== "1.7.2" ||
        target.loader?.loader !== "forge" ||
        launch?.status !== "preparing"
      )
        throw error;
      maySignIn = false;
      await offerLegacyFixer(target, player, launch, server, world);
    }
  } catch (error) {
    if (isCommandError(error) && error.kind === "cancelled") {
      library.launches.delete(id);
    } else if (maySignIn && isCommandError(error) && SIGN_IN_KINDS.has(error.kind)) {
      library.launches.delete(id);
      needsSignIn = error;
    } else {
      library.setLaunch(id, {
        status: "failed",
        server,
        world,
        error: isCommandError(error) ? error : UNKNOWN_ERROR,
      });
    }
  } finally {
    starting.delete(id);
  }
  if (
    needsSignIn &&
    session.active === player &&
    (await signInToPlay(needsSignIn)) &&
    library.byId.get(id)?.createdAt === target?.createdAt
  ) {
    await start(id, server, world, false);
  }
}

async function offerLegacyFixer(
  { id, createdAt, name, version, loader }: Instance,
  player: string | null,
  launch: Extract<LaunchState, { status: "preparing" }>,
  server: string | null,
  world: string | null,
) {
  const build = loader?.version;
  const canRetry = () => {
    const instance = library.byId.get(id);
    return (
      !!player &&
      !!createdAt &&
      session.active === player &&
      !session.changing &&
      !session.signingIn &&
      library.launches.get(id) === launch &&
      !launch.cancelQueuedPlay &&
      instance?.id === id &&
      instance.createdAt === createdAt &&
      instance.version === version &&
      instance.loader?.loader === "forge" &&
      instance.loader.version === build
    );
  };
  let approved = false;
  if (canRetry()) {
    launch.askingFixer = true;
    try {
      approved = await ask(
        `${t("errors.legacyJavaFixer")}\n\n${t("instances.installLegacyJavaFixer")}`,
        { title: name, okLabel: t("project.install"), cancelLabel: t("create.cancel") },
      );
    } catch (error) {
      if (canRetry()) throw error;
    } finally {
      launch.askingFixer = false;
    }
  }
  if (!approved || !canRetry()) {
    if (library.launches.get(id) === launch) library.launches.delete(id);
    return;
  }
  await api.launchInstance(id, server, world, createdAt);
}

/** Cancel the download during launch and restore the Play button. */
export async function cancelStart(id: string) {
  const launch = library.launches.get(id);
  if (launch?.status !== "preparing" || launch.cancelling) return;
  launch.cancelling = true;
  if (starting.has(id)) launch.cancelQueuedPlay = true;
  if (launch.askingFixer) return;
  try {
    await api.cancelLaunch(id);
  } catch (error) {
    if (library.launches.get(id) !== launch) return;
    if (isCommandError(error) && error.kind === "cancelled") return;
    void notify({ kind: "error", title: instanceName(id), body: describeError(error) });
  } finally {
    launch.cancelling = false;
  }
}

export function instanceName(id: string) {
  return library.byId.get(id)?.name ?? id;
}

/** Ask the game to save and quit. Keep that status on the button until it exits. */
export async function stop(id: string) {
  const launch = library.launches.get(id);
  if (launch?.status !== "running" || launch.stopping) return;
  launch.stopping = true;
  try {
    if (await api.stopInstance(id)) return;
    // The game may have exited or another window may already be stopping it.
    const current = (await api.runningGames()).find((game) => game.id === id);
    if (library.launches.get(id) !== launch) return;
    if (current) launch.stopping = current.stopping;
    else library.launches.delete(id);
  } catch {
    if (library.launches.get(id) !== launch) return;
    launch.stopping = false;
    void notify({ kind: "error", title: instanceName(id), body: t("instances.stopFailed") });
  }
}

/** Discord shows the running instance or an idle message below the launcher's name. */
export function discordPresence(): DiscordPresence {
  for (const [id, launch] of library.launches) {
    if (launch.status !== "running") continue;
    const instance = library.byId.get(id);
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
  const current = library.byId.get(id);
  if (current && current.createdAt !== instance.createdAt) return;
  if (!current) {
    listChanged = true;
    library.instances = [instance, ...library.instances];
  }
  if (!library.tasks.has(id))
    library.setTask(id, { stage: "importing", filesDone: 0, filesTotal: 0, percent: 0 });
}

export function reportLaunch(progress: LaunchProgress) {
  const { instanceId: id, stage, percent, transfer } = progress;
  if (!starting.has(id) && !preparing.has(id)) return;
  const launch = library.launches.get(id);
  if (launch?.status === "running") return;
  if (launch?.status === "preparing") {
    launch.stage = stage;
    launch.percent = percent;
    launch.transfer = transfer;
  } else {
    library.setLaunch(id, { status: "preparing", stage, percent, transfer });
  }
}

export function reportContent(progress: ContentProgress) {
  const { instanceId: id, stage, filesDone, filesTotal, percent } = progress;
  if (stage === null) {
    library.tasks.delete(id);
    return;
  }
  const task = library.tasks.get(id);
  if (task) {
    task.stage = stage;
    task.filesDone = filesDone;
    task.filesTotal = filesTotal;
    task.percent = percent;
  } else {
    library.setTask(id, { stage, filesDone, filesTotal, percent });
  }
}
