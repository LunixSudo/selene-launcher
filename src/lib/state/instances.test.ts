import { beforeEach, expect, test, vi } from "vitest";
import { api, type ImportResult, type Instance, type LaunchProgress } from "#lib/api.ts";
import { notify } from "#lib/notify.ts";

const subscriptions = vi.hoisted(() => new Map<string, Promise<void>>());
const events = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    await subscriptions.get(name);
    events.set(name, handler);
    return () => {
      if (events.get(name) === handler) events.delete(name);
    };
  },
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({}) }));
vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("#lib/notify.ts", () => ({ notify: vi.fn() }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("./settings.svelte", () => ({ settings: { afterLaunch: "keep" } }));
vi.mock("./accounts.svelte", () => ({ signInToPlay: vi.fn() }));
vi.mock("#lib/api.ts", () => ({
  isCommandError: (value: unknown) => !!value && typeof value === "object" && "kind" in value,
  api: {
    installModpack: vi.fn(),
    updateModpack: vi.fn(),
    instances: vi.fn(async () => []),
    runningGames: vi.fn(async () => []),
    takeStartupLaunch: vi.fn(async () => null),
    takeMissedCrashes: vi.fn(async () => ({})),
    prefetchJava: vi.fn(async () => {}),
    logUiError: vi.fn(async () => {}),
    prepareInstance: vi.fn(async () => {}),
    launchInstance: vi.fn(async () => {}),
    stopInstance: vi.fn(async () => true),
  },
}));

function emit(name: string, payload: unknown) {
  const handler = events.get(name);
  if (!handler) throw new Error(`No listener for ${name}`);
  handler({ payload });
}

beforeEach(() => {
  vi.resetModules();
  vi.clearAllMocks();
  events.clear();
  subscriptions.clear();
});

async function listenToGames() {
  const { GameEvents } = await import("./game-events.svelte.ts");
  const games = new GameEvents();
  await games.connect();
  return games;
}

test("a failed subscription cleans up even late listeners and can be retried", async () => {
  const { GameEvents } = await import("./game-events.svelte.ts");
  const late = Promise.withResolvers<void>();
  subscriptions.set("game-log", Promise.reject(new Error("failed")));
  subscriptions.set("launch-progress", late.promise);
  const games = new GameEvents();
  await games.connect();
  expect(games.failed).toBe(true);
  expect(events.size).toBe(0);
  expect(api.takeStartupLaunch).not.toHaveBeenCalled();
  late.resolve();
  await late.promise;
  await Promise.resolve();
  expect(events.size).toBe(0);
  subscriptions.clear();
  await games.connect();
  expect(games.failed).toBe(false);
  expect(events.size).toBe(7);
  expect(api.takeStartupLaunch).toHaveBeenCalledTimes(1);
  games.disconnect();
  expect(events.size).toBe(0);
});

test("a missing crash report does not stop recovery, shortcuts or background downloads", async () => {
  const { library } = await import("./instances.svelte.ts");
  vi.mocked(api.takeMissedCrashes).mockRejectedValueOnce(new Error("unavailable"));
  vi.mocked(api.runningGames).mockResolvedValueOnce([{ id: "running", stopping: false }]);
  vi.mocked(api.takeStartupLaunch).mockResolvedValueOnce("demo");
  const games = await listenToGames();
  expect(games.failed).toBe(false);
  expect(library.launches.running.status).toBe("running");
  expect(api.launchInstance).toHaveBeenCalledWith("demo", null, null);
  expect(api.logUiError).toHaveBeenCalledTimes(1);
  expect(api.prefetchJava).toHaveBeenCalledTimes(1);
  expect(api.instances).toHaveBeenCalledTimes(1);
});

test("reconnecting recovers a launch that finished while events were unavailable", async () => {
  const { library, play, downloadItems } = await import("./instances.svelte.ts");
  library.instances = [{ id: "demo" } as Instance];
  library.loaded = true;
  await play("demo");
  expect(downloadItems()).toHaveLength(1);
  vi.mocked(api.runningGames).mockResolvedValueOnce([{ id: "demo", stopping: false }]);
  await listenToGames();
  expect(library.launches.demo.status).toBe("running");
  expect(downloadItems()).toHaveLength(0);
});

test("an exit during startup takes priority over a delayed running-games snapshot", async () => {
  const { library } = await import("./instances.svelte.ts");
  const snapshot = Promise.withResolvers<{ id: string; stopping: boolean }[]>();
  vi.mocked(api.runningGames).mockReturnValueOnce(snapshot.promise);
  const connecting = listenToGames();
  await vi.waitFor(() => expect(api.runningGames).toHaveBeenCalled());
  emit("game-exited", { instanceId: "demo" });
  snapshot.resolve([{ id: "demo", stopping: false }]);
  await connecting;
  expect(library.launches.demo).toBeUndefined();
});

test("disconnecting before startup finishes ignores the late launch request", async () => {
  const { GameEvents } = await import("./game-events.svelte.ts");
  const games = new GameEvents();
  const request = Promise.withResolvers<string | null>();
  vi.mocked(api.takeStartupLaunch).mockReturnValueOnce(request.promise);
  const connecting = games.connect();
  await vi.waitFor(() => expect(api.takeStartupLaunch).toHaveBeenCalled());
  games.disconnect();
  request.resolve("demo");
  await connecting;
  expect(events.size).toBe(0);
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(api.prefetchJava).not.toHaveBeenCalled();
});

test("progress updates the same task until completion and preserves file counts", async () => {
  const { library, activity } = await import("./instances.svelte.ts");
  await listenToGames();
  const progress = {
    instanceId: "demo",
    stage: "installing",
    filesDone: 1,
    filesTotal: 5,
    bytesDone: 29,
    bytesTotal: 100,
  };
  emit("content-progress", progress);
  const task = library.tasks.demo;
  expect(task.percent).toBe(29);
  emit("content-progress", { ...progress, filesDone: 2 });
  expect(library.tasks.demo).toBe(task);
  expect(task.filesDone).toBe(2);
  emit("content-progress", { ...progress, stage: "updating", bytesDone: 100 });
  expect(task).toMatchObject({ stage: "updating", percent: 100 });
  emit("content-progress", { ...progress, stage: null });
  expect(activity("demo")).toBeNull();
});

test("startup and navigation share the same library read", async () => {
  const { loadInstances, library } = await import("./instances.svelte.ts");
  const list = Promise.withResolvers<Instance[]>();
  vi.mocked(api.instances).mockReturnValueOnce(list.promise);
  const loading = loadInstances();
  await listenToGames();
  expect(api.instances).toHaveBeenCalledTimes(1);
  list.resolve([]);
  await loading;
  expect(library.loaded).toBe(true);
});

test("a game event during a read refreshes the list before callers resume", async () => {
  const { loadInstances, library } = await import("./instances.svelte.ts");
  const list = Promise.withResolvers<Instance[]>();
  vi.mocked(api.instances).mockReturnValueOnce(list.promise);
  const loading = loadInstances();
  await listenToGames();
  emit("game-started", "demo");
  list.reject(new Error("stale read"));
  await loading;
  expect(api.instances).toHaveBeenCalledTimes(2);
  expect(library.loadError).toBeNull();
});

test("Play takes over a download only once, including the gap before game-started", async () => {
  const { activity, prepare, play, library } = await import("./instances.svelte.ts");
  await listenToGames();
  const download = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(download.promise);
  prepare("demo");
  const progress: LaunchProgress = {
    instanceId: "demo",
    stage: "files",
    bytesDone: 3,
    bytesTotal: 5,
  };
  emit("launch-progress", progress);
  expect(activity("demo")?.background).toBe(true);
  const preparing = library.launches.demo;
  emit("launch-progress", { ...progress, stage: "java" });
  expect(library.launches.demo).toBe(preparing);
  expect(preparing).toMatchObject({ stage: "java", percent: 60 });
  const first = play("demo");
  const second = play("demo");
  download.resolve();
  await Promise.all([first, second]);
  await play("demo");
  expect(api.launchInstance).toHaveBeenCalledTimes(1);
  emit("game-started", "demo");
  emit("launch-progress", progress);
  expect(library.launches.demo.status).toBe("running");
});

test("a failed stop can be retried, a pending stop cannot be repeated", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockRejectedValueOnce(new Error("busy"));
  await stop("demo");
  expect(notify).toHaveBeenCalledWith("demo", "instances.stopFailed");
  expect(library.launches.demo).toMatchObject({ stopping: false });
  await Promise.all([stop("demo"), stop("demo")]);
  expect(api.stopInstance).toHaveBeenCalledTimes(2);
  expect(library.launches.demo).toMatchObject({ status: "running", stopping: true });
  emit("game-exited", { instanceId: "demo" });
  expect(library.launches.demo).toBeUndefined();
});

test("a missed exit does not leave the Stop button disabled", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockResolvedValueOnce(false);
  await stop("demo");
  expect(library.launches.demo).toBeUndefined();
});

test("a stop already accepted by the launcher stays pending until exit", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockResolvedValueOnce(false);
  vi.mocked(api.runningGames).mockResolvedValueOnce([{ id: "demo", stopping: true }]);
  await stop("demo");
  expect(library.launches.demo).toMatchObject({ status: "running", stopping: true });
});

test("a late stop response cannot clear a new game with the same id", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockResolvedValueOnce(false);
  const snapshot = Promise.withResolvers<{ id: string; stopping: boolean }[]>();
  vi.mocked(api.runningGames).mockReturnValueOnce(snapshot.promise);
  const stopping = stop("demo");
  await vi.waitFor(() => expect(api.runningGames).toHaveBeenCalledTimes(2));
  emit("game-exited", { instanceId: "demo" });
  emit("game-started", "demo");
  snapshot.resolve([]);
  await stopping;
  expect(library.launches.demo.status).toBe("running");
});

function interruptedPack(id = "demo") {
  return {
    id,
    name: "Test",
    createdAt: "2026-12-13T00:00:00Z",
    pack: {
      source: "modrinth",
      projectId: "pack",
      versionId: "v1",
      versionName: "One",
      installing: "v2",
    },
  } as Instance;
}

test("a new catalog install keeps its own error and clears it after recovery", async () => {
  const { library, installModpack, resumePack } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  const ready = interruptedPack();
  if (!saved.pack || !ready.pack) throw new Error("Missing pack");
  saved.pack.installing = saved.pack.versionId;
  delete ready.pack.installing;
  const error = { kind: "invalidPack", message: "broken archive", instanceId: saved.id };
  vi.mocked(api.installModpack).mockRejectedValueOnce(error);
  vi.mocked(api.instances).mockResolvedValueOnce([saved]);
  await installModpack("modrinth", "pack", "v1", "Test");
  expect(library.packErrors.demo).toEqual(error);
  expect(library.instances).toEqual([saved]);
  const download = { title: "Required", url: "https://example.invalid/mod" };
  library.importManual = [download];
  vi.mocked(api.updateModpack).mockResolvedValueOnce({
    instance: ready,
    manual: [download],
    modsLeftBehind: false,
  });
  await resumePack(saved);
  await resumePack(saved);
  expect(api.updateModpack).toHaveBeenCalledExactlyOnceWith("demo", "v1");
  expect(library.importError).toBeNull();
  expect(library.packErrors.demo).toBeUndefined();
  expect(library.importManual).toEqual([download]);
});

test("failure keeps the pack blocked until a single explicit retry succeeds", async () => {
  const { library, prepareAll, prepare, play, resumePack } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  library.instances = [saved];
  library.loaded = true;
  const error = { kind: "network", message: "offline" };
  vi.mocked(api.updateModpack).mockRejectedValueOnce(error);
  await prepareAll();
  await vi.waitFor(() => expect(library.packErrors.demo).toEqual(error));
  await prepareAll();
  prepare("demo");
  await play("demo");
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(api.updateModpack).toHaveBeenCalledTimes(1);
  expect(api.updateModpack).toHaveBeenCalledWith("demo", "v2");
  const retry = Promise.withResolvers<ImportResult>();
  vi.mocked(api.updateModpack).mockReturnValueOnce(retry.promise);
  const first = resumePack(saved);
  await resumePack(saved);
  expect(api.updateModpack).toHaveBeenCalledTimes(2);
  const ready = interruptedPack();
  if (!ready.pack) throw new Error("Missing pack");
  delete ready.pack.installing;
  ready.pack.versionId = "v2";
  retry.resolve({ instance: ready, manual: [], modsLeftBehind: false });
  await first;
  expect(library.packErrors.demo).toBeUndefined();
  expect(library.instances[0].pack?.installing).toBeUndefined();
  expect(api.prepareInstance).toHaveBeenCalledExactlyOnceWith("demo");
  await play("demo");
  expect(api.launchInstance).toHaveBeenCalledTimes(1);
});

test("a replacement instance never receives the previous download or its error", async () => {
  const { library, resumePack } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  const replacement = { ...saved, createdAt: "2026-12-13T01:00:00Z" };
  const late = Promise.withResolvers<ImportResult>();
  vi.mocked(api.updateModpack).mockReturnValueOnce(late.promise);
  library.instances = [saved];
  const pending = resumePack(saved);
  library.instances = [replacement];
  late.resolve({ instance: saved, manual: [], modsLeftBehind: true });
  await pending;
  expect(library.instances[0].createdAt).toBe(replacement.createdAt);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

test("failed manual updates reload the pending release from disk", async () => {
  const { library, updatePack, play } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  const old = interruptedPack();
  if (!old.pack) throw new Error("Missing pack");
  delete old.pack.installing;
  library.instances = [old];
  vi.mocked(api.instances).mockResolvedValueOnce([saved]);
  const error = { kind: "diskFull", message: "no space" };
  vi.mocked(api.updateModpack).mockRejectedValueOnce(error);
  await expect(updatePack(old, "v2")).rejects.toEqual(error);
  expect(library.instances[0].pack?.installing).toBe("v2");
  expect(library.packErrors.demo).toEqual(error);
  await play("demo");
  expect(api.launchInstance).not.toHaveBeenCalled();
});
