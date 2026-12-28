import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  api,
  type CatalogItem,
  type InstallPreview,
  type InstallResult,
  type Instance,
} from "#lib/api.ts";
import { type LocalServer, local } from "#lib/local-servers.ts";
import { IRIS } from "./catalog-actions.svelte.ts";
import { CatalogJournal, type SavedQueue } from "./catalog-journal.ts";
import type { PendingSelection } from "./catalog-queue.svelte.ts";
import { CatalogSessions } from "./catalog-sessions.svelte.ts";
import { filesBusy, library } from "./instances.svelte.ts";
import { toasts } from "./toasts.svelte.ts";

vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("#lib/notify.ts", () => ({ notify: vi.fn() }));

const profile = {
  id: "sky",
  version: "1.21.4",
  createdAt: "original",
  name: "Sky",
  loader: { loader: "fabric", version: "0.16.0" },
} as Instance;
const server: LocalServer = {
  id: "server",
  version: "1.21.4",
  name: "Survival",
  engine: "paper",
  build: "232",
  port: 25565,
  memoryMb: 2048,
};
const success = { installed: 1, manual: [] };

function item(id: string): PendingSelection {
  return { id, title: id, kind: "mod", source: "modrinth", approved: [] };
}

function snapshot(...items: PendingSelection[]): SavedQueue {
  const { id, version, loader, createdAt } = profile;
  return { target: { type: "instance", id, version, loader, createdAt, world: null }, items };
}

function serverQueue(...items: PendingSelection[]): SavedQueue {
  const { id, version, engine, build } = server;
  return { target: { type: "server", id, version, engine, build }, items };
}

function store(...initial: SavedQueue[]) {
  let saved = structuredClone(initial);
  return {
    read: vi.fn(async () => structuredClone(saved)),
    save: vi.fn(async (next: SavedQueue[]) => {
      saved = structuredClone(next);
    }),
    snapshot: () => structuredClone(saved),
  };
}

function preview(project: CatalogItem, queued = false, dependencyHash?: string): InstallPreview {
  const requested = {
    project,
    title: project.id,
    kind: "mod" as const,
    sha1: "a".repeat(40),
    requested: true,
  };
  const mods = [requested];
  if (dependencyHash)
    mods.push({
      ...requested,
      project: { id: "library", source: project.source },
      title: "Library",
      sha1: dependencyHash,
      requested: false,
    });
  return { ticket: queued ? null : 73, mods, manual: [] };
}

async function start(disk: ReturnType<typeof store>) {
  const sessions = new CatalogSessions(new CatalogJournal(disk));
  await sessions.start(Promise.resolve());
  return sessions;
}

beforeEach(() => {
  library.instances = [profile];
  library.catalogInstalls.clear();
  library.launches.clear();
  library.tasks.clear();
  library.loadError = null;
  toasts.length = 0;
  vi.spyOn(api, "instances").mockResolvedValue([profile]);
  vi.spyOn(api, "installedProjects").mockResolvedValue({});
  vi.spyOn(api, "previewInstall").mockImplementation(async (_id, _kind, _world, [first], queued) =>
    preview(first ?? item("missing"), queued),
  );
  vi.spyOn(api, "installPlannedContent").mockResolvedValue(success);
  vi.spyOn(local, "list").mockResolvedValue([server]);
  vi.spyOn(local, "observeConsole").mockResolvedValue(() => {});
  vi.spyOn(local, "console").mockResolvedValue({ first: 0, end: 0, phase: "stopped", lines: [] });
  vi.spyOn(local, "addons").mockResolvedValue([]);
  vi.spyOn(local, "previewAddon").mockImplementation(async (_id, project, queued) =>
    preview(project, !!queued),
  );
  vi.spyOn(local, "install").mockResolvedValue("a".repeat(40));
});

afterEach(() => {
  vi.restoreAllMocks();
});

test("legacy shader catalogs skip the Iris prompt and still list installed shaders", async () => {
  const sessions = await start(store());
  for (const loader of [
    "legacyfabric",
    "ornithe",
    "ornithequilt",
    "liteloader",
    "rift",
    "modloader",
  ] as const) {
    const game = { ...profile, loader: { loader, version: "1" } };
    library.instances = [game];
    const actions = sessions.instance(game, "shaderPack", null, "curseforge", vi.fn());
    await actions.refresh();
    expect(actions.hasIris).toBeNull();
    expect(actions.canChange).toBe(true);
    await actions.requestInstall(IRIS, "mod");
    expect(api.previewInstall).not.toHaveBeenCalled();
    sessions.release(actions);
  }
  expect(api.installedProjects).toHaveBeenCalledTimes(6);
  expect(api.installedProjects).toHaveBeenCalledWith("sky", "shaderPack", null, "curseforge");
  library.instances = [profile];
  const fabric = sessions.instance(profile, "shaderPack", null, "curseforge", vi.fn());
  await fabric.refresh();
  expect(fabric.hasIris).toBe(false);
  expect(api.installedProjects).toHaveBeenCalledWith("sky", "mod", null, "modrinth");
  sessions.release(fabric);
});

test("checkpoint writes stay ordered even when older disk writes are slow", async () => {
  const disk = store();
  const gate = Promise.withResolvers<void>();
  const save = disk.save.getMockImplementation();
  disk.save.mockImplementationOnce(async (entries) => {
    await gate.promise;
    await save?.(entries);
  });
  const journal = new CatalogJournal(disk);
  const old = journal.update([snapshot(item("one"))]);
  await vi.waitFor(() => expect(disk.save).toHaveBeenCalledOnce());
  void journal.update([snapshot(item("one"), item("two"))]);
  const last = journal.update([]);
  expect(disk.save).toHaveBeenCalledOnce();
  gate.resolve();
  await Promise.all([old, last]);
  expect(disk.save).toHaveBeenCalledTimes(2);
  expect(disk.snapshot()).toEqual([]);
});

test("a click is durable before lookup finishes and native writes wait for durable approval", async () => {
  const disk = store();
  const sessions = await start(disk);
  const lookup = Promise.withResolvers<InstallPreview>();
  const approve = Promise.withResolvers<void>();
  vi.mocked(api.previewInstall).mockReturnValueOnce(lookup.promise);
  const owner = sessions.instance(profile, "mod", null, "modrinth", vi.fn());
  await owner.refresh();
  const checked = owner.requestInstall(item("One"));
  await sessions.flush();
  expect(disk.snapshot()).toEqual([snapshot(item("One"))]);
  expect(filesBusy(profile.id)).toBe(true);
  lookup.resolve(preview(item("One"), false, "b".repeat(40)));
  await checked;
  expect(sessions.progressing).toBe(false);
  expect(sessions.decision?.queue).toBe(owner.queue);
  const save = disk.save.getMockImplementation();
  disk.save.mockImplementationOnce(async (entries) => {
    await approve.promise;
    await save?.(entries);
  });
  const downloading = owner.queue.install();
  await vi.waitFor(() => expect(disk.save).toHaveBeenCalledTimes(2));
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  approve.resolve();
  await downloading;
  await sessions.flush();
  expect(disk.save.mock.calls[1]?.[0][0]?.items[0]?.approved).toHaveLength(2);
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(disk.snapshot()).toEqual([]);
  expect(filesBusy(profile.id)).toBe(false);
});

test("restoring skips a file committed just before power loss and resumes the remaining selection", async () => {
  const disk = store(snapshot(item("one"), item("two")));
  vi.mocked(api.installedProjects).mockResolvedValue({
    "modrinth:one": { fileName: "one.jar", sha1: "a".repeat(40) },
  });
  const sessions = await start(disk);
  await vi.waitFor(() => expect(disk.snapshot()).toEqual([]));
  expect(api.installPlannedContent).toHaveBeenCalledExactlyOnceWith(
    "sky",
    "mod",
    null,
    [{ id: "two", source: "modrinth" }],
    73,
  );
  expect(sessions.active.size).toBe(0);
});

test("a restored queue only reuses exact approvals and rechecks the head after a stale ticket", async () => {
  const first = item("one");
  first.approved = [{ source: "modrinth", id: "library", kind: "mod", sha1: "b".repeat(40) }];
  const disk = store(snapshot(first));
  vi.mocked(api.previewInstall)
    .mockResolvedValueOnce(preview(first, false, "b".repeat(40)))
    .mockResolvedValueOnce(preview(first, false, "c".repeat(40)));
  vi.mocked(api.installPlannedContent).mockResolvedValueOnce(null);
  const sessions = await start(disk);
  await vi.waitFor(() =>
    expect(sessions.decision?.queue.preview?.mods[1]?.sha1).toBe("c".repeat(40)),
  );
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(sessions.progressing).toBe(false);
  await sessions.decision?.queue.cancelInstall();
  await sessions.flush();
  expect(disk.snapshot()).toEqual([]);
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
});

test("unapproved dependencies still require a decision after a restart", async () => {
  const disk = store(snapshot(item("one")));
  vi.mocked(api.previewInstall).mockResolvedValue(preview(item("one"), false, "b".repeat(40)));
  const sessions = await start(disk);
  await vi.waitFor(() => expect(sessions.decision).toBeDefined());
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  await sessions.decision?.queue.install();
  await sessions.flush();
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(disk.snapshot()).toEqual([]);
});

test("leaving the catalog keeps the writer, positions and reservations until completion", async () => {
  const disk = store();
  const sessions = await start(disk);
  const transfer = Promise.withResolvers<InstallResult>();
  vi.mocked(api.installPlannedContent).mockReturnValueOnce(transfer.promise);
  const old = vi.fn();
  const owner = sessions.instance(profile, "mod", null, "modrinth", old);
  await owner.refresh();
  const first = owner.requestInstall(item("one"));
  await vi.waitFor(() => expect(api.installPlannedContent).toHaveBeenCalledOnce());
  await owner.requestInstall(item("two"));
  sessions.release(owner);
  await sessions.flush();
  expect(disk.snapshot()[0]?.items.map((i) => i.id)).toEqual(["one", "two"]);
  expect(JSON.stringify(disk.snapshot())).not.toMatch(/ticket|https?:|\.jar/);
  const current = vi.fn();
  const again = sessions.instance(profile, "mod", null, "modrinth", current);
  expect(again).toBe(owner);
  expect(again.status(item("two"))).toBe("queued");
  again.queue.cancelPending();
  await sessions.flush();
  expect(disk.snapshot()[0]?.items.map((i) => i.id)).toEqual(["one"]);
  expect(sessions.progressing).toBe(true);
  transfer.resolve(success);
  await first;
  await sessions.flush();
  expect(old).not.toHaveBeenCalled();
  expect(current).toHaveBeenCalledOnce();
  expect(disk.snapshot()).toEqual([]);
});

test("reused instance ids and changed server builds never receive old requests", async () => {
  const disk = store(snapshot(item("one")), serverQueue(item("two")));
  vi.mocked(api.instances).mockResolvedValue([{ ...profile, createdAt: "replacement" }]);
  vi.mocked(local.list).mockResolvedValue([{ ...server, build: "233" }]);
  await start(disk);
  await vi.waitFor(() => expect(disk.snapshot()).toEqual([]));
  expect(api.previewInstall).not.toHaveBeenCalled();
  expect(local.previewAddon).not.toHaveBeenCalled();
});

test("a deleted world drops only its data packs and never falls back to another world", async () => {
  const entry = snapshot({ ...item("pack"), kind: "dataPack" }, item("one"));
  if (entry.target.type === "instance") entry.target.world = "old";
  const disk = store(entry);
  vi.spyOn(api, "worlds").mockResolvedValue([]);
  await start(disk);
  await vi.waitFor(() => expect(disk.snapshot()).toEqual([]));
  expect(api.worlds).toHaveBeenCalledWith("sky");
  expect(api.installPlannedContent).toHaveBeenCalledExactlyOnceWith(
    "sky",
    "mod",
    null,
    [{ id: "one", source: "modrinth" }],
    73,
  );
});

test("a server can recover after a restart, but not while it is running", async () => {
  const request = serverQueue(item("plugin"));
  const disk = store(request);
  vi.mocked(local.console).mockResolvedValueOnce({ first: 0, end: 0, phase: "running", lines: [] });
  const sessions = await start(disk);
  await vi.waitFor(() => expect(toasts).toHaveLength(1));
  expect(local.install).not.toHaveBeenCalled();
  expect(disk.snapshot()).toEqual([request]);
  const saved = sessions.waiting.get("server:server");
  if (!saved) throw Error("missing queue");
  await sessions.resume(saved);
  await vi.waitFor(() => expect(disk.snapshot()).toEqual([]));
  expect(local.install).toHaveBeenCalledExactlyOnceWith("server", "plugin", "modrinth", 73);
});

test("offline startup preserves the queue for retry without an automatic retry loop", async () => {
  const disk = store(snapshot(item("one"), item("two")));
  vi.mocked(api.installedProjects).mockRejectedValueOnce({ kind: "network", message: "offline" });
  const sessions = await start(disk);
  const current = () => sessions.active.get("instance:sky")?.queue;
  await vi.waitFor(() => expect(current()?.paused).toBe(true));
  expect(sessions.progressing).toBe(false);
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  expect(disk.snapshot()[0]?.items).toHaveLength(2);
  current()?.retry();
  await vi.waitFor(() => expect(disk.snapshot()).toEqual([]));
  expect(vi.mocked(api.installPlannedContent).mock.calls.map((call) => call[3][0]?.id)).toEqual([
    "one",
    "two",
  ]);
});

test("a failed checkpoint blocks writes, then retries safely when storage recovers", async () => {
  const disk = store();
  const sessions = await start(disk);
  disk.save.mockRejectedValue(new Error("disk full"));
  const owner = sessions.instance(profile, "mod", null, "modrinth", vi.fn());
  await owner.refresh();
  await owner.requestInstall(item("one"));
  expect(owner.queue.paused).toBe(true);
  expect(api.installPlannedContent).not.toHaveBeenCalled();
  expect(toasts).toHaveLength(1);
  disk.save.mockResolvedValue(undefined);
  owner.queue.retry();
  await vi.waitFor(() => expect(api.installPlannedContent).toHaveBeenCalledOnce());
});

test("failed refresh after the last write releases the profile and clears its checkpoint", async () => {
  const disk = store();
  const sessions = await start(disk);
  const owner = sessions.instance(profile, "mod", null, "modrinth", vi.fn());
  await owner.refresh();
  vi.mocked(api.installedProjects).mockRejectedValueOnce({ kind: "network", message: "offline" });
  await owner.requestInstall(item("one"));
  await sessions.flush();
  expect(api.installPlannedContent).toHaveBeenCalledOnce();
  expect(owner.snapshotError).toBeTruthy();
  expect(filesBusy(profile.id)).toBe(false);
  expect(sessions.active.size).toBe(0);
  expect(disk.snapshot()).toEqual([]);
});

test("switching away from a paused data pack lets later mods continue", async () => {
  const disk = store();
  const sessions = await start(disk);
  const owner = sessions.instance(profile, "dataPack", "First", "modrinth", vi.fn());
  await owner.refresh();
  vi.mocked(api.previewInstall).mockRejectedValueOnce({ kind: "network", message: "offline" });
  await owner.requestInstall(item("pack"));
  expect(owner.queue.paused).toBe(true);
  owner.select("mod", "modrinth", null);
  await owner.refresh();
  await owner.requestInstall(item("one"));
  expect(owner.queue.size).toBe(2);
  owner.select("dataPack", "modrinth", "Second");
  await vi.waitFor(() => expect(api.installPlannedContent).toHaveBeenCalledOnce(), {
    timeout: 500,
  });
  await sessions.flush();
  expect(vi.mocked(api.installPlannedContent).mock.calls[0]?.[3][0]?.id).toBe("one");
  expect(disk.snapshot()).toEqual([]);
});
