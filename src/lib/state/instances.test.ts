import { assert, beforeEach, expect, test, vi } from "vitest";
import {
  api,
  type ImportResult,
  type InstallResult,
  type Instance,
  type LaunchProgress,
} from "#lib/api.ts";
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
vi.mock("./settings.svelte", () => ({
  settings: { afterLaunch: "keep", instanceBackdrops: {}, pinned: [] },
}));
vi.mock("./accounts.svelte", () => ({ session: { active: null }, signInToPlay: vi.fn() }));
vi.mock("#lib/api.ts", () => ({
  isCommandError: (value: unknown) => !!value && typeof value === "object" && "kind" in value,
  api: {
    discoverInstances: vi.fn(),
    stopInstanceScan: vi.fn(async () => {}),
    importExternalInstance: vi.fn(),
    importPack: vi.fn(),
    installModpack: vi.fn(),
    installContent: vi.fn(),
    createInstance: vi.fn(),
    duplicateInstance: vi.fn(),
    deleteInstance: vi.fn(),
    updateModpack: vi.fn(),
    updateContent: vi.fn(async () => 0),
    instances: vi.fn(async () => []),
    runningGames: vi.fn(async () => []),
    takeStartupLaunch: vi.fn(async () => null),
    takeMissedCrashes: vi.fn(async () => ({})),
    prefetchJava: vi.fn(async () => {}),
    logUiError: vi.fn(async () => {}),
    prepareInstance: vi.fn(async () => {}),
    cancelLaunch: vi.fn(async () => {}),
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

test("the owning catalog can queue during installation but cannot bypass other file locks", async () => {
  const { filesBusy, library } = await import("./instances.svelte.ts");
  const task = library.setTask("sky", {
    stage: "installing",
    filesDone: 0,
    filesTotal: 1,
    percent: 0,
  });
  expect(filesBusy("sky")).toBe(true);
  expect(filesBusy("sky", true)).toBe(false);
  for (const stage of ["copying", "importing", "updating"] as const) {
    task.stage = stage;
    expect(filesBusy("sky", true)).toBe(true);
  }
  task.stage = "installing";
  library.setLaunch("sky", { status: "running", since: 0 });
  expect(filesBusy("sky", true)).toBe(true);
  expect(filesBusy("other", true)).toBe(false);
});

test("local imports survive a pending library read without starting downloads or the game", async () => {
  const { library, loadInstances } = await import("./instances.svelte.ts");
  const source = {
    id: "external",
    launcher: "Prism Launcher",
    name: "Sky",
    version: "1.21.1",
    loader: null,
    imported: false,
    shared: false,
  };
  const saved: Instance = {
    id: "sky",
    name: source.name,
    version: source.version,
    loader: source.loader,
    createdAt: "today",
    lastPlayed: null,
    maxMemoryMb: null,
    icon: null,
    cover: null,
    playSeconds: 0,
    autoJavaArgs: true,
    javaArgs: "",
    javaPath: null,
    group: null,
    pack: null,
  };
  const old = Promise.withResolvers<Instance[]>();
  vi.mocked(api.instances).mockReturnValueOnce(old.promise).mockResolvedValueOnce([saved]);
  vi.mocked(api.discoverInstances).mockResolvedValueOnce({ instances: [source], skipped: 0 });
  vi.mocked(api.importExternalInstance).mockResolvedValueOnce(saved);
  const reading = loadInstances();
  await library.external.scan();
  expect(library.external.selected.has(source.id)).toBe(true);
  await library.external.copy();
  expect(library.instances).toEqual([saved]);
  old.resolve([]);
  await reading;
  expect(library.instances).toEqual([saved]);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(api.launchInstance).not.toHaveBeenCalled();
});

test("a late save cannot change another instance that reused the same folder", async () => {
  const { library, patchInstance } = await import("./instances.svelte.ts");
  const old = { id: "sky", createdAt: "first" } as Instance;
  const current = { ...old, name: "New", createdAt: "second", maxMemoryMb: 2048 };
  library.instances = [current];
  patchInstance(old, { maxMemoryMb: 4096 });
  expect(library.instances).toEqual([current]);
});

test("a late card response cannot replace newer JVM settings", async () => {
  const { library, patchInstance } = await import("./instances.svelte.ts");
  const old = { id: "sky", createdAt: "first", name: "Old", javaArgs: "" } as Instance;
  const current = { ...old, javaArgs: "-Xlog:gc" };
  library.instances = [current];
  patchInstance(old, { name: "Updated" });
  expect(library.instances).toEqual([{ ...current, name: "Updated" }]);
});

test("the library keeps the failure visible until the retry returns and shares a pending read", async () => {
  const { library, loadInstances } = await import("./instances.svelte.ts");
  const error = { kind: "io", message: "test" };
  vi.mocked(api.instances).mockRejectedValueOnce(error);
  const initial = loadInstances();
  expect(library.loading).toBe(true);
  await initial;
  expect(library.loading).toBe(false);
  expect(library.loaded).toBe(true);
  expect(library.loadError).toEqual(error);
  const scan = Promise.withResolvers<Instance[]>();
  vi.mocked(api.instances).mockReturnValueOnce(scan.promise);
  const retry = loadInstances();
  expect(loadInstances()).toBe(retry);
  expect(library.loading).toBe(true);
  expect(library.loadError).toEqual(error);
  scan.resolve([{ id: "sky" } as Instance]);
  await retry;
  expect(library.loading).toBe(false);
  expect(library.loadError).toBeNull();
  expect(library.byId.has("sky")).toBe(true);
  expect(api.instances).toHaveBeenCalledTimes(2);
});

test("a slow copy blocks conflicting actions only on its source and releases it after failure", async () => {
  const { activity, duplicateInstance, filesBusy, library, play } = await import(
    "./instances.svelte.ts"
  );
  const source = { id: "sky", createdAt: "first" } as Instance;
  library.instances = [source];
  const pending = Promise.withResolvers<Instance>();
  vi.mocked(api.duplicateInstance).mockReturnValueOnce(pending.promise);
  const copying = duplicateInstance(source, "Copy");
  expect(filesBusy("sky")).toBe(true);
  expect(filesBusy("other")).toBe(false);
  expect(activity("sky")?.label).toBe("launch.copying");
  await Promise.all([play("sky"), duplicateInstance(source, "Copy")]);
  expect(api.duplicateInstance).toHaveBeenCalledTimes(1);
  expect(api.launchInstance).not.toHaveBeenCalled();
  pending.reject({ kind: "io" });
  await expect(copying).rejects.toMatchObject({ kind: "io" });
  expect(filesBusy("sky")).toBe(false);
  expect(activity("sky")).toBeNull();
  expect(library.instances).toEqual([source]);
});

test.each(["create", "duplicate"] as const)(
  "a refresh that finishes before %s does not duplicate or overwrite a card",
  async (operation) => {
    const { library, createInstance, duplicateInstance, refreshInstances } = await import(
      "./instances.svelte.ts"
    );
    const response = Promise.withResolvers<Instance>();
    const instance = { id: "glacier", name: "Glacier", createdAt: "first" } as Instance;
    const edited = { ...instance, name: "Ice Valley" };
    const command = operation === "create" ? api.createInstance : api.duplicateInstance;
    vi.mocked(command).mockReturnValueOnce(response.promise);
    const pending =
      operation === "create"
        ? createInstance(instance.name, "1.21.4", null)
        : duplicateInstance({ id: "original", createdAt: "source" }, instance.name);
    vi.mocked(api.instances).mockResolvedValueOnce([edited]);
    await refreshInstances();
    response.resolve(instance);
    await pending;
    expect(library.instances).toEqual([edited]);
  },
);

test("a late creation cannot install starter mods in a replacement with the same id", async () => {
  const { library, createInstance } = await import("./instances.svelte.ts");
  const original = { id: "glacier", name: "Glacier", createdAt: "original" } as Instance;
  const replacement = { ...original, createdAt: "replacement" };
  vi.mocked(api.createInstance).mockResolvedValueOnce(original);
  const pending = createInstance(original.name, "1.21.4", { loader: "fabric", version: "1" }, [
    "sodium",
  ]);
  library.instances = [replacement];
  await expect(pending).rejects.toMatchObject({ kind: "unknownInstance" });
  expect(api.installContent).not.toHaveBeenCalled();
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(library.instances).toEqual([replacement]);
});

test("a late import event cannot mark a replacement as downloading", async () => {
  const { library, registerImport } = await import("./instances.svelte.ts");
  const instance = { id: "home", createdAt: "first" } as Instance;
  library.instances = [{ ...instance, createdAt: "second" }];
  registerImport(instance);
  expect(library.tasks.has("home")).toBe(false);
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
  expect(library.launches.get("running")?.status).toBe("running");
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
  expect(library.launches.get("demo")?.status).toBe("running");
  expect(downloadItems()).toHaveLength(0);
});

test("instance ids that match object properties still launch normally", async () => {
  const { library, play, downloadItems } = await import("./instances.svelte.ts");
  library.instances = [{ id: "constructor" } as Instance, { id: "toString" } as Instance];
  expect(downloadItems()).toEqual([]);
  await play("constructor");
  expect(api.launchInstance).toHaveBeenCalledExactlyOnceWith("constructor", null, null);
  expect(downloadItems().map(({ instance }) => instance.id)).toEqual(["constructor"]);
});

test("a delayed session error cannot ask the next player to sign in", async ({
  onTestFinished,
}) => {
  const { library, play } = await import("./instances.svelte.ts");
  const { session, signInToPlay } = await import("./accounts.svelte.ts");
  onTestFinished(() => {
    session.active = null;
  });
  const instance = { ...interruptedPack(), pack: null };
  library.instances = [instance];
  const request = Promise.withResolvers<never>();
  vi.mocked(api.launchInstance).mockReturnValueOnce(request.promise);
  session.active = "alex";
  const playing = play(instance.id);
  session.active = "sam";
  request.reject({ kind: "sessionExpired", message: "" });
  await playing;
  expect(signInToPlay).not.toHaveBeenCalled();
  expect(library.launches.has(instance.id)).toBe(false);
});

test("a sign-in only restarts the instance the player originally chose", async () => {
  const { library, play } = await import("./instances.svelte.ts");
  const { signInToPlay } = await import("./accounts.svelte.ts");
  const original = interruptedPack();
  original.pack = null;
  library.instances = [original];
  vi.mocked(api.launchInstance).mockRejectedValueOnce({
    kind: "notSignedIn",
    message: "no session",
  });
  const signingIn = Promise.withResolvers<boolean>();
  vi.mocked(signInToPlay).mockReturnValueOnce(signingIn.promise);
  const playing = play(original.id);
  await vi.waitFor(() => expect(signInToPlay).toHaveBeenCalledTimes(1));
  library.instances = [{ ...original, createdAt: "2026-12-13T04:30:00Z" }];
  signingIn.resolve(true);
  await playing;
  expect(api.launchInstance).toHaveBeenCalledTimes(1);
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
  expect(library.launches.get("demo")).toBeUndefined();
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
    percent: 29,
  };
  emit("content-progress", progress);
  const task = library.tasks.get("demo");
  assert.isDefined(task);
  expect(task.percent).toBe(29);
  emit("content-progress", { ...progress, filesDone: 2 });
  expect(library.tasks.get("demo")).toBe(task);
  expect(task.filesDone).toBe(2);
  emit("content-progress", { ...progress, stage: "updating", filesDone: 5, percent: 100 });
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

const changed = {
  id: "sky",
  name: "Sky",
  createdAt: "first",
  version: "1.20.1",
  loader: { loader: "quilt", version: "0.29.2" },
} as Instance;
const allExtras = { updatePacks: true, updateShaders: true, download: true };

test("a version change queues each edit and the download without leaving gaps for Play", async () => {
  const { activity, filesBusy, library, play, prepareAll, reportContent } = await import(
    "./instances.svelte.ts"
  );
  const { finishVersionChange } = await import("./version-change.ts");
  library.instances = [{ ...changed, version: "1.21.4" }];
  library.loaded = true;
  const packs = Promise.withResolvers<number>();
  const shaders = Promise.withResolvers<number>();
  vi.mocked(api.updateContent)
    .mockReturnValueOnce(packs.promise)
    .mockReturnValueOnce(shaders.promise);
  const done = finishVersionChange(changed, allExtras);
  expect(library.byId.get("sky")?.version).toBe("1.20.1");
  expect(api.updateContent).toHaveBeenCalledExactlyOnceWith("sky", "resourcePack", null);
  expect(activity("sky")?.label).toBe("launch.updating");
  expect(filesBusy("sky")).toBe(true);
  await Promise.all([play("sky"), prepareAll()]);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(api.launchInstance).not.toHaveBeenCalled();
  packs.resolve(1);
  await Promise.resolve();
  reportContent({ instanceId: "sky", stage: null, filesDone: 1, filesTotal: 1, percent: 100 });
  expect(api.updateContent).toHaveBeenLastCalledWith("sky", "shaderPack", null);
  expect(filesBusy("sky")).toBe(true);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  shaders.resolve(2);
  await done;
  expect(api.prepareInstance).toHaveBeenCalledExactlyOnceWith("sky");
  expect(filesBusy("sky")).toBe(false);
  expect(notify).not.toHaveBeenCalled();
});

test("optional update errors are reported once and do not skip the next category", async () => {
  const { library } = await import("./instances.svelte.ts");
  const { finishVersionChange } = await import("./version-change.ts");
  library.instances = [changed];
  vi.mocked(api.updateContent)
    .mockRejectedValueOnce({ kind: "network", message: "private details" })
    .mockRejectedValueOnce({ kind: "core", message: "private details" });
  await finishVersionChange(changed, allExtras);
  expect(api.updateContent).toHaveBeenCalledTimes(2);
  expect(api.prepareInstance).toHaveBeenCalledExactlyOnceWith("sky");
  expect(notify).toHaveBeenCalledTimes(1);
  const notice = vi.mocked(notify).mock.calls[0]?.[0];
  expect(notice?.body).toContain("errors.network");
  expect(notice?.body).toContain("errors.core");
  expect(notice?.body).not.toContain("private details");
});

test("one network interruption produces a single explanation for both kinds of packs", async () => {
  const { library } = await import("./instances.svelte.ts");
  const { finishVersionChange } = await import("./version-change.ts");
  library.instances = [changed];
  const offline = { kind: "network", message: "service error" };
  vi.mocked(api.updateContent).mockRejectedValueOnce(offline).mockRejectedValueOnce(offline);
  await finishVersionChange(changed, { ...allExtras, download: false });
  const body = vi.mocked(notify).mock.calls[0]?.[0].body;
  expect(body).toContain("content.kinds.resourcePack");
  expect(body).toContain("content.kinds.shaderPack");
  expect(body?.match(/errors\.network/g)).toHaveLength(1);
  expect(api.prepareInstance).not.toHaveBeenCalled();
});

test("version extras cannot update or prepare a replacement with the same id", async () => {
  const { library } = await import("./instances.svelte.ts");
  const { finishVersionChange } = await import("./version-change.ts");
  library.instances = [changed];
  const task = Promise.withResolvers<number>();
  vi.mocked(api.updateContent).mockReturnValueOnce(task.promise);
  const done = finishVersionChange(changed, allExtras);
  library.instances = [{ ...changed, createdAt: "other" }];
  task.reject({ kind: "network" });
  await done;
  expect(api.updateContent).toHaveBeenCalledTimes(1);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

test("a new instance shows preparation before the first byte and reports the active stage", async () => {
  const { activity, downloadItems, filesBusy, library, prepare, reportLaunch } = await import(
    "./instances.svelte.ts"
  );
  const instance = { id: "sky", createdAt: "first" } as Instance;
  library.instances = [instance];
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare(instance.id);
  expect(activity("sky")).toEqual({ label: "launch.preparing", percent: 0, background: true });
  expect(downloadItems().map(({ instance }) => instance.id)).toEqual(["sky"]);
  expect(filesBusy("sky")).toBe(false);
  reportLaunch({ instanceId: "sky", stage: "loader", percent: 12 });
  expect(activity("sky")).toEqual({ label: "launch.loader", percent: 12, background: true });
  pending.resolve();
  await ready;
  expect(activity("sky")).toBeNull();
  expect(downloadItems()).toEqual([]);
});

test("unknown library sizes use a file count, and Play waits for the active transfer once", async () => {
  const { activity, filesBusy, library, play, prepare, reportLaunch } = await import(
    "./instances.svelte.ts"
  );
  library.instances = [{ id: "sky", createdAt: "first" } as Instance];
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare("sky");
  const transfer = { filesDone: 0, filesTotal: 3, bytesDone: 23_706, bytesTotal: 0 };
  reportLaunch({ instanceId: "sky", stage: "files", percent: 0, transfer });
  expect(activity("sky")).toMatchObject({
    label: "launch.filesCount",
    count: "0/3",
    transfer,
    background: true,
  });
  const first = play("sky", null, "island");
  const second = play("sky");
  expect(filesBusy("sky")).toBe(true);
  expect(activity("sky")?.background).toBe(false);
  expect(api.launchInstance).not.toHaveBeenCalled();
  reportLaunch({
    instanceId: "sky",
    stage: "files",
    percent: 33,
    transfer: { ...transfer, filesDone: 1 },
  });
  expect(activity("sky")?.count).toBe("1/3");
  reportLaunch({
    instanceId: "sky",
    stage: "files",
    percent: 100,
    transfer: { ...transfer, filesDone: 3 },
  });
  expect(activity("sky")?.label).toBe("launch.finishing");
  reportLaunch({ instanceId: "sky", stage: "java", percent: 24 });
  expect(activity("sky")).toEqual({
    label: "launch.java",
    component: "Java",
    percent: 24,
    background: false,
  });
  pending.resolve();
  await Promise.all([first, second, ready]);
  expect(api.launchInstance).toHaveBeenCalledExactlyOnceWith("sky", null, "island");
});

test.each(["cancelled", "network", "replaced"])("a queued start stops on %s", async (reason) => {
  const { activity, library, play, prepare, reportLaunch } = await import("./instances.svelte.ts");
  library.instances = [{ id: "sky", createdAt: "first" } as Instance];
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare("sky");
  const transfer = { filesDone: 1, filesTotal: 3, bytesDone: 500, bytesTotal: 1000 };
  reportLaunch({ instanceId: "sky", stage: "files", percent: 50, transfer });
  expect(activity("sky")).toMatchObject({
    label: "launch.files",
    component: "Minecraft",
    percent: 50,
  });
  const start = play("sky");
  if (reason === "replaced") {
    library.instances = [{ id: "sky", createdAt: "second" } as Instance];
    pending.resolve();
  } else {
    pending.reject({ kind: reason });
  }
  await Promise.all([ready, start]);
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(activity("sky")).toBeNull();
  if (reason === "network") {
    expect(library.launches.get("sky")).toMatchObject({
      status: "failed",
      error: { kind: "network" },
    });
  } else {
    expect(library.launches.has("sky")).toBe(false);
  }
});

test("cancelling while the last file is being saved also cancels the queued start", async () => {
  const { cancelStart, library, play, prepare, reportLaunch } = await import(
    "./instances.svelte.ts"
  );
  library.instances = [{ id: "sky", createdAt: "first" } as Instance];
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare("sky");
  const transfer = { filesDone: 1, filesTotal: 1, bytesDone: 100, bytesTotal: 100 };
  reportLaunch({ instanceId: "sky", stage: "files", percent: 100, transfer });
  const start = play("sky");
  await cancelStart("sky");
  pending.resolve();
  await Promise.all([ready, start]);
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(library.launches.has("sky")).toBe(false);
});

test("a failed preparation can be retried without launching a game", async () => {
  const { activity, downloadFailures, filesBusy, library, prepare } = await import(
    "./instances.svelte.ts"
  );
  const instance = { id: "sky", createdAt: "first" } as Instance;
  library.instances = [instance];
  const error = { kind: "network", message: "Failed to fetch" };
  vi.mocked(api.prepareInstance).mockRejectedValueOnce(error);
  await prepare("sky");
  expect(activity("sky")).toBeNull();
  expect(downloadFailures()).toEqual([{ instance, error }]);
  expect(filesBusy("sky")).toBe(false);
  await prepare("sky");
  expect(downloadFailures()).toEqual([]);
  expect(api.prepareInstance).toHaveBeenCalledTimes(2);
  expect(api.launchInstance).not.toHaveBeenCalled();
});

test("cancelled preparations and stale errors never replace a newer launch", async () => {
  const { library, prepare, play, reportLaunch } = await import("./instances.svelte.ts");
  library.instances = [{ id: "sky", createdAt: "first" } as Instance];
  vi.mocked(api.prepareInstance).mockRejectedValueOnce({ kind: "cancelled" });
  await prepare("sky");
  expect(library.launches.has("sky")).toBe(false);
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare("sky");
  const started = play("sky");
  reportLaunch({ instanceId: "sky", stage: "java", percent: 17 });
  pending.reject({ kind: "network" });
  await Promise.all([ready, started]);
  expect(library.launches.get("sky")).toMatchObject({
    status: "preparing",
    stage: "java",
    percent: 17,
  });
});

test("a failed cancellation can be retried and keeps the original download visible", async () => {
  const { activity, cancelStart, library, prepare } = await import("./instances.svelte.ts");
  library.instances = [{ id: "sky", name: "Quilt 1.20.1", createdAt: "first" } as Instance];
  const pending = Promise.withResolvers<void>();
  const cancel = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  vi.mocked(api.cancelLaunch).mockReturnValueOnce(cancel.promise);
  const ready = prepare("sky");
  const first = cancelStart("sky");
  const second = cancelStart("sky");
  expect(api.cancelLaunch).toHaveBeenCalledExactlyOnceWith("sky");
  cancel.reject({ kind: "alreadyRunning", message: "private details" });
  await Promise.all([first, second]);
  expect(notify).toHaveBeenCalledExactlyOnceWith({
    kind: "error",
    title: "Quilt 1.20.1",
    body: "errors.alreadyRunning",
  });
  expect(activity("sky")?.background).toBe(true);
  await cancelStart("sky");
  expect(api.cancelLaunch).toHaveBeenCalledTimes(2);
  pending.reject({ kind: "cancelled" });
  await ready;
  expect(activity("sky")).toBeNull();
});

test("a cancellation arriving after the game started leaves the game alone", async () => {
  const { cancelStart, library } = await import("./instances.svelte.ts");
  library.setLaunch("sky", { status: "preparing", stage: "loader", percent: 99 });
  const cancel = Promise.withResolvers<void>();
  vi.mocked(api.cancelLaunch).mockReturnValueOnce(cancel.promise);
  const first = cancelStart("sky");
  library.setLaunch("sky", { status: "running", since: 500 });
  cancel.reject({ kind: "alreadyRunning" });
  await first;
  await cancelStart("sky");
  expect(api.cancelLaunch).toHaveBeenCalledTimes(1);
  expect(library.launches.get("sky")).toEqual({ status: "running", since: 500 });
  expect(notify).not.toHaveBeenCalled();
});

test("a late download error cannot follow a deleted instance into its replacement", async () => {
  const { deleteInstance, library, prepare } = await import("./instances.svelte.ts");
  const old = { id: "sky", createdAt: "first" } as Instance;
  library.instances = [old];
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
  const ready = prepare("sky");
  await deleteInstance(old);
  library.instances = [{ ...old, createdAt: "second" }];
  pending.reject({ kind: "network" });
  await ready;
  expect(library.launches.has("sky")).toBe(false);
});

test("quick startup checks stay quiet but a slow one appears in Downloads", async () => {
  const { downloadItems, library, prepareAll } = await import("./instances.svelte.ts");
  library.loaded = true;
  library.instances = [{ id: "sky", createdAt: "first" } as Instance];
  vi.useFakeTimers();
  try {
    const quick = prepareAll();
    expect(downloadItems()).toEqual([]);
    await quick;
    const pending = Promise.withResolvers<void>();
    vi.mocked(api.prepareInstance).mockReturnValueOnce(pending.promise);
    const slow = prepareAll();
    await vi.advanceTimersByTimeAsync(500);
    expect(downloadItems()).toHaveLength(1);
    pending.resolve();
    await slow;
    expect(downloadItems()).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  } finally {
    vi.useRealTimers();
  }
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
    percent: 60,
  };
  emit("launch-progress", progress);
  expect(activity("demo")?.background).toBe(true);
  const preparing = library.launches.get("demo");
  emit("launch-progress", { ...progress, stage: "java" });
  expect(library.launches.get("demo")).toBe(preparing);
  expect(preparing).toMatchObject({ stage: "java", percent: 60 });
  const first = play("demo");
  const second = play("demo");
  download.resolve();
  await Promise.all([first, second]);
  await play("demo");
  expect(api.launchInstance).toHaveBeenCalledTimes(1);
  emit("game-started", "demo");
  emit("launch-progress", progress);
  expect(library.launches.get("demo")?.status).toBe("running");
});

test("a failed stop can be retried, a pending stop cannot be repeated", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockRejectedValueOnce(new Error("busy"));
  await stop("demo");
  expect(notify).toHaveBeenCalledWith({
    kind: "error",
    title: "demo",
    body: "instances.stopFailed",
  });
  expect(library.launches.get("demo")).toMatchObject({ stopping: false });
  await Promise.all([stop("demo"), stop("demo")]);
  expect(api.stopInstance).toHaveBeenCalledTimes(2);
  expect(library.launches.get("demo")).toMatchObject({ status: "running", stopping: true });
  emit("game-exited", { instanceId: "demo" });
  expect(library.launches.get("demo")).toBeUndefined();
});

test("a missed exit does not leave the Stop button disabled", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockResolvedValueOnce(false);
  await stop("demo");
  expect(library.launches.get("demo")).toBeUndefined();
});

test("a stop already accepted by the launcher stays pending until exit", async () => {
  const { stop, library } = await import("./instances.svelte.ts");
  await listenToGames();
  emit("game-started", "demo");
  vi.mocked(api.stopInstance).mockResolvedValueOnce(false);
  vi.mocked(api.runningGames).mockResolvedValueOnce([{ id: "demo", stopping: true }]);
  await stop("demo");
  expect(library.launches.get("demo")).toMatchObject({ status: "running", stopping: true });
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
  expect(library.launches.get("demo")?.status).toBe("running");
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

test("overlapping drops share two slots and report failures by file name", async () => {
  const { library } = await import("./instances.svelte.ts");
  const first = Promise.withResolvers<ImportResult>();
  const second = Promise.withResolvers<ImportResult>();
  const io = { kind: "io", message: "read" };
  const broken = { kind: "invalidPack", message: "corrupt" };
  const incoming = vi
    .mocked(api.importPack)
    .mockReturnValueOnce(first.promise)
    .mockReturnValueOnce(second.promise)
    .mockRejectedValueOnce(broken)
    .mockRejectedValueOnce({ kind: "cancelled", message: "stopped" });
  const a = library.imports.fromFiles([
    "X:/packs/One.zip",
    "two.MRPACK",
    "X:/packs/One.zip",
    "readme.md",
  ]);
  const b = library.imports.fromFiles(["two.MRPACK", "X:\\other\\three.zip", "four.zip"]);
  expect(incoming).toHaveBeenCalledTimes(2);
  expect(library.imports.pending.size).toBe(4);
  first.reject(io);
  await vi.waitFor(() => expect(incoming).toHaveBeenCalledTimes(4));
  second.reject({ kind: "cancelled", message: "stopped" });
  await Promise.all([a, b]);
  expect(library.imports.pending.size).toBe(0);
  expect(library.imports.failures).toEqual([
    { title: "One.zip", error: io },
    { title: "three.zip", error: broken },
  ]);
});

test("a failed drop is visible away from the library without exposing the file path", async () => {
  const { library } = await import("./instances.svelte.ts");
  vi.mocked(api.importPack)
    .mockRejectedValueOnce({ kind: "cancelled", message: "stopped" })
    .mockRejectedValueOnce({ kind: "invalidPack", message: "D:/private/pack.zip" });
  await library.imports.fromFiles(["D:/private/pack.zip"]);
  expect(notify).not.toHaveBeenCalled();
  await library.imports.fromFiles(["D:/private/pack.zip"]);
  expect(notify).toHaveBeenCalledExactlyOnceWith({
    kind: "error",
    title: "instances.import",
    body: "errors.invalidPack",
    action: { label: "instances.open", run: expect.any(Function) },
  });
  expect(library.imports.failures[0]?.title).toBe("pack.zip");
});

test("one multi-file import sends one notification and rereads the list once", async () => {
  const { library } = await import("./instances.svelte.ts");
  const saved = ["one", "two", "three"].map((id) => ({ ...interruptedPack(), id, pack: null }));
  for (const instance of saved) {
    vi.mocked(api.importPack).mockResolvedValueOnce({
      instance,
      manual: [],
      modsLeftBehind: false,
    });
  }
  vi.mocked(api.instances).mockResolvedValueOnce(saved);
  await library.imports.fromFiles(["one.mrpack", "two.zip", "three.zip"]);
  expect(api.instances).toHaveBeenCalledTimes(1);
  expect(notify).toHaveBeenCalledTimes(1);
  expect(library.instances).toEqual(saved);
});

test("a second install of the same catalog project waits for a new selection", async () => {
  const { library } = await import("./instances.svelte.ts");
  const delayed = Promise.withResolvers<ImportResult>();
  vi.mocked(api.installModpack).mockReturnValueOnce(delayed.promise);
  const first = library.imports.fromCatalog("modrinth", "pack", "v2", "Test");
  expect(library.imports.pending.has("modrinth:pack")).toBe(true);
  await library.imports.fromCatalog("modrinth", "pack", "v3", "Test");
  expect(api.installModpack).toHaveBeenCalledTimes(1);
  delayed.reject({ kind: "network", message: "test" });
  await first;
  expect(library.imports.pending.size).toBe(0);
  expect(library.imports.failures).toEqual([
    { title: "Test", error: { kind: "network", message: "test" } },
  ]);
});

test("parallel imports keep each pack's manual files without duplicate links", async () => {
  const { library } = await import("./instances.svelte.ts");
  const first = interruptedPack("first");
  const second = interruptedPack("second");
  if (first.pack) delete first.pack.installing;
  if (second.pack) delete second.pack.installing;
  const a = { title: "First file", url: "https://example.invalid/a" };
  const b = { title: "Second file", url: "https://example.invalid/b" };
  const delayed = Promise.withResolvers<ImportResult>();
  const instances = [first, second];
  library.instances = instances;
  vi.mocked(api.instances).mockResolvedValueOnce(instances);
  vi.mocked(api.importPack)
    .mockReturnValueOnce(delayed.promise)
    .mockResolvedValueOnce({ instance: second, manual: [b, a], modsLeftBehind: false });
  const pending = library.imports.fromFiles(["first.zip"]);
  await library.imports.fromFiles(["second.zip"]);
  delayed.resolve({ instance: first, manual: [a, a], modsLeftBehind: false });
  await pending;
  expect(vi.mocked(notify).mock.calls.at(-1)?.[0]).toMatchObject({
    kind: "info",
    body: "notify.manualImport",
  });
  expect(library.manualPacks).toEqual([
    { instance: second, files: [b, a] },
    { instance: first, files: [a] },
  ]);
  library.dismissDownloads(second);
  expect(library.manualPacks).toEqual([{ instance: first, files: [a] }]);
  library.instances = [{ ...first, createdAt: "2026-12-19T00:00:00Z" }];
  expect(library.manualPacks).toEqual([]);
});

test("a late import result cannot prepare a new instance in the same folder", async () => {
  const { library } = await import("./instances.svelte.ts");
  const previous = interruptedPack("same");
  if (previous.pack) delete previous.pack.installing;
  const next = { ...previous, createdAt: "2026-12-19T00:00:00Z" };
  library.instances = [next];
  library.setLaunch(next.id, { status: "running", since: 0 });
  vi.mocked(api.instances).mockResolvedValueOnce([next]);
  vi.mocked(api.importPack).mockResolvedValueOnce({
    instance: previous,
    manual: [],
    modsLeftBehind: false,
  });
  expect(await library.imports.fromFiles(["late.zip"])).toBeNull();
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(library.launches.get(next.id)?.status).toBe("running");
});

test("a new catalog install keeps its own error and clears it after recovery", async () => {
  const { library, resumePack } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  const ready = interruptedPack();
  if (!saved.pack || !ready.pack) throw new Error("Missing pack");
  saved.pack.installing = saved.pack.versionId;
  delete ready.pack.installing;
  const error = { kind: "invalidPack", message: "broken archive", instanceId: saved.id };
  vi.mocked(api.installModpack).mockRejectedValueOnce(error);
  vi.mocked(api.instances).mockResolvedValueOnce([saved]);
  await library.imports.fromCatalog("modrinth", "pack", "v1", "Test");
  expect(library.packErrors.get("demo")).toEqual(error);
  expect(library.instances).toEqual([saved]);
  const download = { title: "Required", url: "https://example.invalid/mod" };
  library.setDownloads(saved, [download]);
  vi.mocked(api.updateModpack).mockResolvedValueOnce({
    instance: ready,
    manual: [download],
    modsLeftBehind: false,
  });
  await resumePack(saved);
  await resumePack(saved);
  expect(api.updateModpack).toHaveBeenCalledExactlyOnceWith(saved, "v1");
  expect(library.imports.failures).toEqual([]);
  expect(library.packErrors.get("demo")).toBeUndefined();
  expect(library.manualPacks).toEqual([{ instance: ready, files: [download] }]);
});

test("failure keeps the pack blocked until a single explicit retry succeeds", async () => {
  const { library, prepareAll, prepare, play, resumePack } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  library.instances = [saved];
  library.loaded = true;
  const error = { kind: "network", message: "offline" };
  vi.mocked(api.updateModpack).mockRejectedValueOnce(error);
  await prepareAll();
  await vi.waitFor(() => expect(library.packErrors.get("demo")).toEqual(error));
  await prepareAll();
  prepare("demo");
  await play("demo");
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(api.updateModpack).toHaveBeenCalledTimes(1);
  expect(api.updateModpack).toHaveBeenCalledWith(saved, "v2");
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
  expect(library.packErrors.get("demo")).toBeUndefined();
  expect(library.instances).toEqual([ready]);
  expect(library.instances[0]?.pack?.installing).toBeUndefined();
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
  expect(library.instances[0]?.createdAt).toBe(replacement.createdAt);
  expect(api.prepareInstance).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

test("recycling an instance clears its transient state only after success", async () => {
  const { library, deleteInstance } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  library.instances = [saved];
  library.updatingPacks.set("demo", saved);
  const { settings } = await import("./settings.svelte.ts");
  settings.pinned = ["demo", "other"];
  const error = { kind: "io", message: "in use" } as const;
  library.packErrors.set("demo", error);
  vi.mocked(api.deleteInstance).mockRejectedValueOnce(error);
  await expect(deleteInstance(saved)).rejects.toEqual(error);
  expect(settings.pinned).toEqual(["demo", "other"]);
  expect(library.instances).toEqual([saved]);
  expect(library.packErrors.get("demo")).toEqual(error);
  await deleteInstance(saved);
  expect(api.deleteInstance).toHaveBeenLastCalledWith(saved.id, saved.createdAt);
  expect(settings.pinned).toEqual(["other"]);
  expect(library.instances).toEqual([]);
  expect(library.updatingPacks.has("demo")).toBe(false);
  expect(library.packErrors.get("demo")).toBeUndefined();
});

test("a late delete leaves a new instance with the same id alone", async () => {
  const { library, deleteInstance } = await import("./instances.svelte.ts");
  const saved = interruptedPack();
  const replacement = { ...saved, createdAt: "2026-12-13T01:00:00Z" };
  const late = Promise.withResolvers<void>();
  vi.mocked(api.deleteInstance).mockReturnValueOnce(late.promise);
  library.instances = [saved];
  const deleting = deleteInstance(saved);
  library.instances = [replacement];
  library.packErrors.set("demo", { kind: "io", message: "new" });
  late.resolve();
  await deleting;
  expect(api.deleteInstance).toHaveBeenCalledExactlyOnceWith(saved.id, saved.createdAt);
  expect(library.instances).toEqual([replacement]);
  expect(library.packErrors.get("demo")?.message).toBe("new");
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
  expect(library.instances[0]?.pack?.installing).toBe("v2");
  expect(library.packErrors.get("demo")).toEqual(error);
  await play("demo");
  expect(api.launchInstance).not.toHaveBeenCalled();
});

test("starter mods finish before background preparation, with Play locked throughout", async () => {
  const { activity, createInstance, library, play, prepareAll } = await import(
    "./instances.svelte.ts"
  );
  const mods = Promise.withResolvers<InstallResult>();
  const loader = { loader: "fabric" as const, version: "0.17.3" };
  const instance = { id: "home", createdAt: "first", loader, name: "Home" } as Instance;
  library.loaded = true;
  vi.mocked(api.createInstance).mockResolvedValueOnce(instance);
  vi.mocked(api.installContent).mockReturnValueOnce(mods.promise);

  const created = await createInstance("Home", "1.21.4", loader, ["sodium"]);
  expect(created.id).toBe("home");
  expect(api.installContent).toHaveBeenCalledExactlyOnceWith("home", "mod", null, [
    { source: "modrinth", id: "sodium" },
  ]);
  expect(activity("home")).toMatchObject({ label: "launch.installing", background: false });
  await Promise.all([play("home"), prepareAll()]);
  expect(api.launchInstance).not.toHaveBeenCalled();
  expect(api.prepareInstance).not.toHaveBeenCalled();
  mods.resolve({ installed: 1, manual: [] });
  await mods.promise;
  expect(library.tasks.has("home")).toBe(false);
  expect(api.prepareInstance).toHaveBeenCalledExactlyOnceWith("home");
});

test("a failed starter mod download keeps the instance playable", async () => {
  const { createInstance, library } = await import("./instances.svelte.ts");
  const instance = { id: "home", name: "Home", createdAt: "original" } as Instance;
  vi.mocked(api.createInstance).mockResolvedValueOnce(instance);
  vi.mocked(api.installContent).mockRejectedValueOnce({ kind: "network" });
  await createInstance("Home", "1.21.4", { loader: "fabric", version: "1" }, ["sodium"]);
  expect(library.byId.get("home")).toEqual(instance);
  expect(library.tasks.size).toBe(0);
  expect(notify).toHaveBeenCalledWith({ kind: "error", title: "Home", body: "errors.network" });
  expect(api.prepareInstance).toHaveBeenCalledExactlyOnceWith("home");
});

test("finishing starter mods cannot affect a replacement that reused the folder", async () => {
  const { createInstance, library } = await import("./instances.svelte.ts");
  const mods = Promise.withResolvers<InstallResult>();
  const instance = { id: "home", name: "Home", createdAt: "original" } as Instance;
  vi.mocked(api.createInstance).mockResolvedValueOnce(instance);
  vi.mocked(api.installContent).mockReturnValueOnce(mods.promise);
  await createInstance("Home", "1.21.4", { loader: "fabric", version: "1" }, ["sodium"]);
  library.instances = [{ ...instance, createdAt: "replacement" }];
  library.setTask("home", { stage: "updating", filesDone: 1, filesTotal: 4, percent: 25 });
  mods.resolve({ installed: 1, manual: [] });
  await mods.promise;
  expect(library.tasks.get("home")?.percent).toBe(25);
  expect(api.prepareInstance).not.toHaveBeenCalled();
});
