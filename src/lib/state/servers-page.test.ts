import { listen } from "@tauri-apps/api/event";
import { afterEach, assert, beforeEach, expect, test, vi } from "vitest";
import type { CatalogHit, CatalogPage } from "#lib/api.ts";
import { type Addon, type LocalServer, local, type Snapshot } from "#lib/local-servers.ts";
import { clearCatalogCache } from "./catalog-cache.ts";
import { catalogs } from "./catalogs.svelte.ts";
import { ServerCatalog } from "./server-catalog.svelte.ts";
import { clearServerEditorState } from "./server-editor.svelte.ts";
import { removeServer, serverLibrary } from "./server-library.svelte.ts";
import { ServersPage } from "./servers-page.svelte.ts";
import { settings } from "./settings.svelte.ts";

vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("#lib/i18n/local-servers.ts", () => ({ serverError: String }));
vi.mock("./server-editor.svelte.ts", () => ({ clearServerEditorState: vi.fn(async () => {}) }));

const server: LocalServer = {
  id: "A",
  name: "First",
  engine: "paper",
  version: "1.20.1",
  build: "3",
  memoryMb: 2048,
  port: 25565,
};
const stopped: Snapshot = { first: 0, phase: "stopped", lines: [], end: 0 };
const running: Snapshot = { first: 0, phase: "running", lines: ["online"], end: 1 };
const addon: Addon = { name: "example.jar", enabled: true, sha1: "abc", fingerprint: 42 };
const hit: CatalogHit = {
  id: "123",
  title: "Test",
  source: "curseforge",
  description: "",
  author: "",
  iconUrl: null,
  downloads: 0,
  pageUrl: "",
};

let page: ServersPage;

beforeEach(() => {
  catalogs.curseforge = true;
  page = new ServersPage();
  serverLibrary.servers = [];
  serverLibrary.failure = null;
  vi.spyOn(local, "observeConsole").mockRejectedValue("unavailable");
  vi.spyOn(local, "console").mockResolvedValue(stopped);
  vi.spyOn(local, "addons").mockResolvedValue([]);
  vi.spyOn(local, "previewAddon").mockImplementation(async (_id, project, queued) => ({
    ticket: queued ? null : 7,
    mods: [{ project, kind: "mod", title: hit.title, sha1: addon.sha1, requested: true }],
    manual: [],
  }));
  vi.spyOn(local, "inspect").mockResolvedValue({ matches: [], failed: [] });
  vi.spyOn(local, "memoryLimit").mockResolvedValue(8192);
});

afterEach(() => {
  clearCatalogCache();
  catalogs.curseforge = false;
  page.dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

test("a failed plugin lookup can be retried while a valid empty result stays cached", async () => {
  vi.mocked(local.console).mockResolvedValue(running);
  const commands = vi.spyOn(local, "commands").mockRejectedValueOnce("busy").mockResolvedValue([]);
  await page.select("A", "A", "paper");
  const first = page.details.declaredCommands();
  expect(page.details.declaredCommands()).toBe(first);
  expect(await first).toBeUndefined();
  expect(await page.details.declaredCommands()).toEqual([]);
  expect(await page.details.declaredCommands()).toEqual([]);
  expect(commands).toHaveBeenCalledTimes(2);
});

test("server output reads by cursor and coalesces changes while a request is in flight", async () => {
  vi.useFakeTimers();
  const unsubscribe = vi.fn();
  const queued = Promise.withResolvers<Snapshot>();
  vi.mocked(local.observeConsole).mockResolvedValueOnce(unsubscribe);
  vi.mocked(local.console)
    .mockResolvedValueOnce(running)
    .mockReturnValueOnce(queued.promise)
    .mockResolvedValueOnce({ ...running, first: 1, end: 3, lines: ["tail"] });
  await page.select("A", "A", "vanilla");
  const notify = vi.mocked(local.observeConsole).mock.calls[0]?.[0];
  assert.isDefined(notify);
  notify({ id: "B", phase: "running", end: 10 });
  await vi.advanceTimersByTimeAsync(5000);
  expect(local.console).toHaveBeenCalledTimes(1);
  notify({ id: "A", phase: "running", end: 2 });
  for (let i = 0; i < 50; i++) notify({ id: "A", phase: "running", end: 3 });
  expect(local.console).toHaveBeenCalledTimes(2);
  queued.resolve({ ...running, end: 2, lines: ["second"] });
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.mocked(local.console).mock.calls).toEqual([
    ["A", 0],
    ["A", 1],
    ["A", 2],
  ]);
  expect(page.details.output.lines).toEqual(["second", "tail"]);
  page.dispose();
  notify({ id: "A", phase: "failed", end: 4 });
  await vi.advanceTimersByTimeAsync(60000);
  expect(unsubscribe).toHaveBeenCalledOnce();
  expect(local.console).toHaveBeenCalledTimes(3);
});

test("hidden output only checks phase changes and reloads the retained tail on return", async () => {
  vi.useFakeTimers();
  vi.mocked(local.observeConsole).mockResolvedValueOnce(vi.fn());
  vi.mocked(local.console)
    .mockResolvedValueOnce(running)
    .mockResolvedValueOnce({ ...stopped, first: 50, end: 51 })
    .mockResolvedValueOnce({ ...stopped, first: 50, end: 51, lines: ["closed"] });
  await page.select("A", "A", "vanilla");
  const notify = vi.mocked(local.observeConsole).mock.calls[0]?.[0];
  assert.isDefined(notify);
  page.details.tab = "worlds";
  notify({ id: "A", phase: "running", end: 50 });
  expect(local.console).toHaveBeenCalledOnce();
  notify({ id: "A", phase: "stopped", end: 51 });
  await vi.advanceTimersByTimeAsync(0);
  expect(local.console).toHaveBeenLastCalledWith("A", Number.MAX_SAFE_INTEGER);
  expect(page.details.running).toBe(false);
  page.details.tab = "console";
  await vi.advanceTimersByTimeAsync(0);
  expect(local.console).toHaveBeenLastCalledWith("A", 1);
  expect(page.details.output.lines).toEqual(["closed"]);
});

test("leaving before subscription finishes releases the native listener without reading logs", async () => {
  const opening = Promise.withResolvers<() => void>();
  const unsubscribe = vi.fn();
  vi.mocked(local.observeConsole).mockReturnValueOnce(opening.promise);
  const old = page.select("A", "A", "vanilla");
  await page.select("B", "B", "vanilla");
  opening.resolve(unsubscribe);
  await old;
  expect(unsubscribe).toHaveBeenCalledOnce();
  expect(local.console).toHaveBeenCalledExactlyOnceWith("B", 0);
});

test("returning to A ignores the first console reply and its polling timer", async () => {
  vi.useFakeTimers();
  const old = Promise.withResolvers<Snapshot>();
  vi.mocked(local.console).mockReturnValueOnce(old.promise);
  const first = page.select("A", "A", "vanilla");
  await vi.advanceTimersByTimeAsync(0);
  await page.select("B", "B", "vanilla");
  await page.select("A", "A", "vanilla");
  old.resolve(running);
  await first;
  await vi.advanceTimersByTimeAsync(2000);
  expect(local.console).toHaveBeenCalledTimes(3);
  expect(page.details.output.lines).toEqual([]);
  expect(page.details.running).toBe(false);
  expect(local.addons).not.toHaveBeenCalled();
});

test("a missing initial status blocks startup until the console recovers", async () => {
  vi.useFakeTimers();
  vi.mocked(local.console).mockRejectedValueOnce("offline");
  const start = vi.spyOn(local, "start").mockResolvedValue();
  const opening = page.select("A", "A", "vanilla");
  expect(page.busy).toBe(true);
  await opening;
  expect(page.details.error).toBe("offline");
  await page.details.start();
  expect(start).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(5000);
  expect(local.console).toHaveBeenCalledTimes(2);
  expect(page.details.error).toBe("");
  expect(page.busy).toBe(false);
  await page.details.start();
  expect(start).toHaveBeenCalledExactlyOnceWith("A");
});

test("a failed poll resumes at the same cursor and stops polling after shutdown", async () => {
  vi.useFakeTimers();
  vi.mocked(local.console)
    .mockResolvedValueOnce(running)
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ ...stopped, lines: ["done"], end: 2 });
  await page.select("A", "A", "vanilla");
  await vi.advanceTimersByTimeAsync(1000);
  expect(page.details.error).toBe("offline");
  expect(page.details.running).toBe(true);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(local.console).toHaveBeenCalledTimes(3);
  expect(local.console).toHaveBeenLastCalledWith("A", 1);
  expect(page.details.output.lines).toEqual(["online", "done"]);
  expect(page.details.error).toBe("");
  expect(page.details.running).toBe(false);
});

test("poll retries keep command errors and stop when leaving the server", async () => {
  vi.useFakeTimers();
  vi.mocked(local.console)
    .mockResolvedValueOnce(running)
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ ...running, lines: [] })
    .mockRejectedValue("offline");
  vi.spyOn(local, "command").mockRejectedValueOnce("command failed");
  await page.select("A", "A", "vanilla");
  await vi.advanceTimersByTimeAsync(1000);
  page.details.command = "list";
  await page.details.sendCommand();
  await vi.advanceTimersToNextTimerAsync();
  expect(local.console).toHaveBeenCalledTimes(3);
  expect(page.details.error).toBe("command failed");
  await vi.advanceTimersToNextTimerAsync();
  await page.select(null);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(local.console).toHaveBeenCalledTimes(4);
});

test("a late addon refresh after an action cannot replace a reopened server's list", async () => {
  vi.spyOn(local, "install").mockResolvedValue(addon.sha1);
  const old = Promise.withResolvers<Addon[]>();
  await page.select("A", "A", "paper");
  vi.mocked(local.addons).mockReturnValueOnce(old.promise);
  page.details.project = "example";
  const installation = page.details.installAddon();
  await vi.waitFor(() => expect(local.addons).toHaveBeenCalledTimes(2));
  await page.select("B", "B", "vanilla");
  vi.mocked(local.addons).mockResolvedValueOnce([addon]);
  await page.select("A", "A", "paper");
  old.resolve([]);
  await installation;
  expect(page.details.addons).toEqual([addon]);
  expect(page.details.error).toBe("");
  expect(page.busy).toBe(false);
});

test("tab changes keep one search and all loaded pages until the server changes", async () => {
  const pending = Promise.withResolvers<CatalogPage>();
  const extra = { ...hit, id: "456" };
  const search = vi
    .spyOn(local, "searchAddons")
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValueOnce({ hits: [extra], hasMore: false });
  await page.select("A", "A", "paper");
  const details = page.details;
  const catalog = details.catalog;
  expect(catalog.opened).toBe(false);
  expect(catalog.schedule(server.id, server.engine, server.version)).toBeUndefined();
  expect(search).not.toHaveBeenCalled();
  details.tab = "catalog";
  const dispose = catalog.schedule(server.id, server.engine, server.version);
  try {
    expect(search).toHaveBeenCalledOnce();
    details.tab = "console";
    expect(catalog.opened).toBe(true);
    pending.resolve({ hits: [hit], hasMore: true });
    await pending.promise;
    details.tab = "catalog";
    expect(catalog.hits).toEqual([hit]);
    await catalog.more();
    const loaded = catalog.hits;
    expect(loaded).toEqual([hit, extra]);
    details.tab = "addons";
    details.tab = "catalog";
    expect(catalog.hits).toBe(loaded);
    expect(search).toHaveBeenCalledTimes(2);
    await page.select("A", "A", "fabric");
    expect(page.details.catalog).not.toBe(catalog);
    expect(page.details.catalog.opened).toBe(true);
    expect(page.details.catalog.hits).toEqual([]);
    await page.select("B", "B", "paper");
    expect(page.details.tab).toBe("console");
    expect(page.details.catalog.opened).toBe(false);
    expect(page.details.catalog.hits).toEqual([]);
  } finally {
    dispose?.();
  }
});

test("returning to a server restores the catalog without carrying over command input", async () => {
  vi.useFakeTimers();
  const search = vi.spyOn(local, "searchAddons").mockResolvedValue({ hits: [hit], hasMore: false });
  await page.select("A", "A", "vanilla");
  const first = page.details;
  first.tab = "catalog";
  first.catalog.preview = "fabric";
  first.catalog.query = "Tide";
  first.catalog.source = "curseforge";
  first.command = "test draft";
  first.catalog.schedule(server.id, "vanilla", server.version);
  await vi.advanceTimersByTimeAsync(300);
  first.catalog.position.top = 412;
  const saved = first.capture();

  await page.select("B", "B", "paper");
  page.details.restore(saved);
  expect(page.details.tab).toBe("console");
  await page.select("A", "A", "vanilla");
  page.details.restore(saved);
  const next = page.details;
  expect(next.tab).toBe("catalog");
  expect(next.command).toBe("");
  expect(next.catalog.position.top).toBe(412);
  next.catalog.schedule(server.id, "vanilla", server.version);
  expect(next.catalog.hits).toEqual([hit]);
  expect(search).toHaveBeenCalledOnce();
  expect(search).toHaveBeenLastCalledWith("A", "curseforge", "Tide", 0, "fabric");
});

test("a saved server search cannot move to another provider", async () => {
  const search = vi.spyOn(local, "searchAddons").mockResolvedValue({ hits: [], hasMore: false });
  await page.select(server.id, server.name, server.engine);
  const { catalog } = page.details;
  catalogs.curseforge = false;
  catalog.restore({ source: "curseforge", query: "Tide", preview: "fabric", top: 410 });
  page.details.tab = "catalog";
  const close = catalog.schedule(server.id, server.engine, server.version);
  expect(catalog.source).toBe("modrinth");
  expect(catalog.query).toBe("");
  expect(catalog.position.top).toBe(0);
  expect(search).toHaveBeenCalledExactlyOnceWith(server.id, "modrinth", "", 0, undefined);
  close?.();
});

test("scrolling cannot repeat a pending or failed page in the server catalog", async () => {
  const next = Promise.withResolvers<CatalogPage>();
  const extra = { ...hit, id: "456" };
  const search = vi
    .spyOn(local, "searchAddons")
    .mockResolvedValueOnce({ hits: [hit], hasMore: true })
    .mockReturnValueOnce(next.promise)
    .mockResolvedValueOnce({ hits: [hit, extra], hasMore: false });
  await page.select("A", "A", "paper");
  page.details.tab = "catalog";
  const catalog = page.details.catalog;
  catalog.source = hit.source;
  const dispose = catalog.schedule(server.id, server.engine, server.version);
  try {
    await vi.waitFor(() => expect(catalog.hasMore).toBe(true));
    const loading = catalog.more();
    expect(catalog.more()).toBeUndefined();
    next.reject("offline");
    await loading;
    expect(catalog.error).toBe("offline");
    expect(catalog.hits).toEqual([hit]);
    expect(catalog.more()).toBeUndefined();
    await catalog.retry();
    expect(catalog.hits).toEqual([hit, extra]);
    expect(catalog.more()).toBeUndefined();
    expect(search.mock.calls.map((call) => call[3])).toEqual([0, 1, 1]);
  } finally {
    dispose?.();
  }
});

test("a server catalog cannot use results from a previous source or a closed dialog", async () => {
  const first = Promise.withResolvers<CatalogPage>();
  const late = Promise.withResolvers<CatalogPage>();
  const search = vi
    .spyOn(local, "searchAddons")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce({ hits: [hit], hasMore: false })
    .mockReturnValueOnce(late.promise);
  await page.select("A", "A", "paper");
  const catalog = page.details.catalog;
  expect(catalog.schedule(server.id, server.engine, server.version)).toBeUndefined();
  expect(search).not.toHaveBeenCalled();
  page.details.tab = "catalog";
  const stop = catalog.schedule(server.id, server.engine, server.version);
  expect(search).toHaveBeenCalledWith("A", "modrinth", "", 0, undefined);
  stop?.();
  catalog.source = "curseforge";
  const second = catalog.schedule(server.id, server.engine, server.version);
  await vi.waitFor(() => expect(catalog.hits).toEqual([hit]));
  first.reject(new Error("network"));
  await Promise.resolve();
  expect(catalog.hits).toEqual([hit]);
  expect(catalog.error).toBe("");
  second?.();
  catalog.source = "modrinth";
  const end = catalog.schedule(server.id, server.engine, server.version);
  expect(search).toHaveBeenCalledTimes(3);
  end?.();
  late.resolve({ hits: [{ ...hit, source: "modrinth" }], hasMore: true });
  await Promise.resolve();
  expect(catalog.hits).toEqual([]);
});

test("Vanilla can preview either engine without changing its server or installing add-ons", async () => {
  const search = vi.spyOn(local, "searchAddons").mockResolvedValue({ hits: [hit], hasMore: false });
  const install = vi.spyOn(local, "install");
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.5", "1.21.4"]);
  await page.select("A", "A", "vanilla");
  const catalog = page.details.catalog;
  page.details.tab = "catalog";
  const stop = catalog.schedule(server.id, "vanilla", server.version);
  expect(search).toHaveBeenLastCalledWith("A", "modrinth", "", 0, "paper");
  stop?.();
  catalog.preview = "fabric";
  catalog.source = "curseforge";
  const end = catalog.schedule(server.id, "vanilla", server.version);
  expect(search).toHaveBeenLastCalledWith("A", "curseforge", "", 0, "fabric");
  await vi.waitFor(() => expect(catalog.hits).toEqual([hit]));
  await page.details.installAddon(hit);
  expect(install).not.toHaveBeenCalled();
  end?.();
  vi.spyOn(local, "changeChoices").mockResolvedValue({ versions: ["1.21.5", "1.21.4"], older: [] });
  await page.form.change({ ...server, engine: "vanilla", version: "1.21.4" }, catalog.preview);
  expect(page.form.engine).toBe("fabric");
  expect(page.form.version).toBe("1.21.4");
  expect(page.form.editing).toBeUndefined();
  expect(page.form.changing?.id).toBe(server.id);
  expect(page.form.canSubmit).toBe(true);
});

test("a catalog installation targets its provider once and refreshes the installed files", async () => {
  const action = Promise.withResolvers<string>();
  const install = vi.spyOn(local, "install").mockReturnValueOnce(action.promise);
  await page.select("A", "A", "fabric");
  const details = page.details;
  details.catalog.hits = [hit];
  details.output.phase = "running";
  await details.installAddon(hit);
  details.output.phase = "stopped";
  await details.installAddon({ ...hit, source: "modrinth" });
  expect(install).not.toHaveBeenCalled();
  vi.mocked(local.addons).mockResolvedValueOnce([addon]);
  const installing = details.installAddon(hit);
  void details.installAddon(hit);
  await vi.waitFor(() => expect(details.installs.status(hit)).toBe("busy"));
  expect(install).toHaveBeenCalledWith("A", "123", "curseforge", 7);
  action.resolve(addon.sha1);
  await installing;
  await details.installAddon(hit);
  expect(install).toHaveBeenCalledTimes(1);
  expect(details.installed.has("curseforge:123")).toBe(true);
  expect(details.installs.active).toBe(false);
  expect(details.addons).toEqual([addon]);
});

test("other server rows queue once during transfer and identification, skipping installed dependencies", async () => {
  const first = Promise.withResolvers<string>();
  const identified = Promise.withResolvers<Awaited<ReturnType<typeof local.inspect>>>();
  const install = vi
    .spyOn(local, "install")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValue("next");
  const dependency = { ...hit, id: "456" };
  const last = { ...hit, id: "789" };
  await page.select("A", "A", "paper");
  const details = page.details;
  details.catalog.hits = [hit, dependency, last];
  vi.mocked(local.addons).mockResolvedValueOnce([
    addon,
    { ...addon, name: "dep.jar", sha1: "dep" },
  ]);
  vi.mocked(local.inspect).mockReturnValueOnce(identified.promise);
  const installing = details.installAddon(hit);
  void details.installAddon(dependency);
  void details.installAddon(dependency);
  await vi.waitFor(() => expect(details.installs.status(dependency)).toBe("queued"));
  expect(install).toHaveBeenCalledOnce();
  first.resolve(addon.sha1);
  await vi.waitFor(() => expect(local.inspect).toHaveBeenCalledOnce());
  void details.installAddon(last);
  await vi.waitFor(() => expect(details.installs.status(last)).toBe("queued"));
  expect(install).toHaveBeenCalledOnce();
  identified.resolve({
    matches: [
      {
        sha1: "dep",
        source: dependency.source,
        project: dependency.id,
        title: "Lib",
        iconUrl: null,
        version: "",
        update: null,
      },
    ],
    failed: [],
  });
  await installing;
  expect(install.mock.calls).toEqual([
    ["A", "123", "curseforge", 7],
    ["A", "789", "curseforge", 7],
  ]);
  expect(details.installs.active).toBe(false);
  expect(details.busy).toBe(false);
});

test("queued server installs stop when the server starts or the user leaves", async () => {
  const install = vi.spyOn(local, "install");
  for (const id of ["A", "B"]) {
    const first = Promise.withResolvers<string>();
    install.mockReturnValueOnce(first.promise);
    await page.select(id, id, "fabric");
    const details = page.details;
    const second = { ...hit, id: "456" };
    details.catalog.hits = [hit, second];
    const installing = details.installAddon(hit);
    void details.installAddon(second);
    await vi.waitFor(() => expect(details.installs.status(hit)).toBe("busy"));
    if (id === "A") details.output.phase = "running";
    else details.dispose();
    first.resolve(addon.sha1);
    await installing;
    expect(details.installs.active).toBe(false);
  }
  expect(install.mock.calls).toEqual([
    ["A", "123", "curseforge", 7],
    ["B", "123", "curseforge", 7],
  ]);
});

test("a failed server job leaves the next project queued and keeps its provider", async () => {
  const first = Promise.withResolvers<string>();
  const install = vi
    .spyOn(local, "install")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValue("next");
  const second = { ...hit, source: "modrinth" as const };
  await page.select("A", "A", "fabric");
  const details = page.details;
  details.catalog.hits = [hit, second];
  const installing = details.installAddon(hit);
  void details.installAddon(second);
  details.catalog.hits = [];
  await vi.waitFor(() => expect(install).toHaveBeenCalledOnce());
  first.reject("incompatibleAddon");
  await installing;
  expect(details.error).toContain("incompatibleAddon");
  expect(install.mock.calls).toEqual([
    ["A", "123", "curseforge", 7],
    ["A", "123", "modrinth", 7],
  ]);
  expect(details.installs.active).toBe(false);
  expect(details.busy).toBe(false);
});

test("a failed server file listing stops queued writes until the user can retry", async () => {
  const install = vi.spyOn(local, "install").mockResolvedValue(addon.sha1);
  await page.select("A", "A", "paper");
  const details = page.details;
  const second = { ...hit, id: "456" };
  details.catalog.hits = [hit, second];
  vi.mocked(local.addons).mockRejectedValueOnce("unavailable");
  const installing = details.installAddon(hit);
  void details.installAddon(second);
  await installing;
  expect(details.canQueueAddon).toBe(false);
  expect(details.installs.active).toBe(false);
  expect(install).toHaveBeenCalledOnce();
  expect(details.listError).toBe("unavailable");
});

test("a failed server installation can be retried without marking the file as installed", async () => {
  const install = vi
    .spyOn(local, "install")
    .mockRejectedValueOnce("incompatibleAddon")
    .mockResolvedValueOnce(addon.sha1);
  await page.select("A", "A", "paper");
  const details = page.details;
  details.catalog.hits = [hit];
  await details.installAddon(hit);
  expect(details.error).toBe("Test · incompatibleAddon");
  expect(details.installed.size).toBe(0);
  await details.installAddon(hit);
  expect(details.error).toBe("");
  expect(install).toHaveBeenCalledTimes(2);
});

test("the catalog targets the primary JAR when a dependency arrives first and lookup fails", async () => {
  const dep = { ...addon, name: "dependency.jar", sha1: "dep" };
  vi.spyOn(local, "install").mockResolvedValue(addon.sha1);
  const remove = vi.spyOn(local, "removeAddon").mockResolvedValue();
  await page.select("A", "A", "paper");
  const details = page.details;
  details.catalog.hits = [hit];
  vi.mocked(local.addons).mockResolvedValueOnce([dep, addon]).mockResolvedValueOnce([dep]);
  vi.mocked(local.inspect).mockRejectedValue(new Error("offline"));
  await details.installAddon(hit);
  const files = details.installed.get("curseforge:123");
  expect(files).toEqual([addon]);
  expect(details.installed.has("modrinth:123")).toBe(false);
  const primary = files?.[0];
  assert.isDefined(primary);
  details.askRemove(primary);
  await details.removeAddon();
  expect(remove).toHaveBeenCalledExactlyOnceWith("A", addon);
  expect(details.addons).toEqual([dep]);
  expect(details.installed.size).toBe(0);
});

test("duplicate files stay distinct in both catalogs, including disabled copies", async () => {
  const other = { ...addon, name: "old.jar", enabled: false };
  const twin = { ...known, source: hit.source, project: hit.id };
  vi.mocked(local.addons).mockResolvedValue([addon, other]);
  vi.mocked(local.inspect).mockResolvedValue({ matches: [known, twin], failed: [] });
  vi.spyOn(local, "enable").mockResolvedValue();
  await page.select("A", "A", "paper");
  const details = page.details;
  expect(details.installed.get("curseforge:123")).toEqual([addon, other]);
  await details.toggleAddon(other);
  const both = [addon, { ...other, enabled: true }];
  expect(details.installed.get("modrinth:abc")).toEqual(both);
  expect(details.installed.get("curseforge:123")).toEqual(both);
  details.askRemove(other);
  expect(details.removeOpen).toBe(false);
});

test("toggling a file does not rescan or contact the catalogs and a failed toggle rolls back", async () => {
  vi.mocked(local.addons).mockResolvedValue([addon]);
  const pending = Promise.withResolvers<void>();
  const enable = vi
    .spyOn(local, "enable")
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValueOnce();
  await page.select("A", "A", "paper");
  const details = page.details;
  const change = details.toggleAddon(addon);
  await details.refreshAddons();
  expect(details.addons).toEqual([{ ...addon, enabled: false }]);
  expect(enable).toHaveBeenCalledWith("A", addon, false);
  pending.reject("staleAddon");
  await change;
  expect(details.error).toBe("staleAddon");
  expect(details.addons[0]).toBe(addon);
  await details.toggleAddon(addon);
  expect(details.addons).toEqual([{ ...addon, enabled: false }]);
  expect(local.addons).toHaveBeenCalledTimes(1);
  expect(local.inspect).toHaveBeenCalledTimes(1);
});

test("the initial addon read cannot overwrite a more recent toggle for the same server", async () => {
  const old = Promise.withResolvers<Addon[]>();
  vi.mocked(local.addons).mockReturnValueOnce(old.promise).mockResolvedValueOnce([addon]);
  vi.spyOn(local, "enable").mockResolvedValue();
  const opening = page.select("A", "A", "paper");
  await vi.waitFor(() => expect(page.details.output.phase).toBe("stopped"));
  const previous = { ...addon, enabled: false };
  page.details.addons = [previous];
  await page.details.toggleAddon(previous);
  expect(local.enable).toHaveBeenCalledExactlyOnceWith("A", previous, true);
  old.resolve([]);
  await opening;
  expect(page.details.addons).toEqual([addon]);
});

test("sending a command preserves the next input and ignores errors after navigation", async () => {
  vi.mocked(local.console).mockResolvedValue(running);
  const sent = Promise.withResolvers<void>();
  const failed = Promise.withResolvers<void>();
  vi.spyOn(local, "command").mockReturnValueOnce(sent.promise).mockReturnValueOnce(failed.promise);
  await page.select("A", "A", "vanilla");
  page.details.command = "/list";
  const first = page.details.sendCommand();
  page.details.command = "help";
  sent.resolve();
  await first;
  expect(local.command).toHaveBeenCalledWith("A", "list");
  expect(page.details.command).toBe("help");
  const second = page.details.sendCommand();
  await page.select("B", "B", "vanilla");
  await page.select("A", "A", "vanilla");
  page.details.command = "say hello";
  failed.reject(new Error("late"));
  await second;
  expect(page.details.command).toBe("say hello");
  expect(page.details.error).toBe("");
  expect(page.busy).toBe(false);
});

test("a delayed polling failure does not invalidate a successful command refresh", async () => {
  vi.useFakeTimers();
  const poll = Promise.withResolvers<Snapshot>();
  vi.mocked(local.console)
    .mockResolvedValueOnce(running)
    .mockReturnValueOnce(poll.promise)
    .mockResolvedValueOnce({ first: 0, phase: "running", lines: ["done"], end: 2 });
  vi.spyOn(local, "command").mockResolvedValue();
  await page.select("A", "A", "vanilla");
  await vi.advanceTimersByTimeAsync(1000);
  page.details.command = "list";
  await page.details.sendCommand();
  poll.reject(new Error("late"));
  await vi.advanceTimersByTimeAsync(0);
  expect(page.details.output.lines).toEqual(["online", "done"]);
  expect(page.details.error).toBe("");
  expect(page.details.command).toBe("");
  page.dispose();
  await vi.advanceTimersByTimeAsync(2000);
  expect(local.console).toHaveBeenCalledTimes(3);
});

test("after disposal an action cannot refresh or clear the entered project", async () => {
  const task = Promise.withResolvers<string>();
  vi.spyOn(local, "install").mockReturnValueOnce(task.promise);
  await page.select("A", "A", "paper");
  page.details.project = "example";
  const pending = page.details.installAddon();
  page.dispose();
  task.resolve(addon.sha1);
  await pending;
  expect(local.console).toHaveBeenCalledTimes(1);
  expect(local.addons).toHaveBeenCalledTimes(1);
  expect(page.details.project).toBe("example");
});

test("changing engines keeps a compatible version and ignores an earlier failure", async () => {
  const late = Promise.withResolvers<string[]>();
  vi.spyOn(local, "versions")
    .mockResolvedValueOnce(["1.20.1"])
    .mockReturnValueOnce(late.promise)
    .mockResolvedValueOnce(["1.21", "1.20.1"])
    .mockResolvedValueOnce(["1.21"]);
  await page.form.show();
  const first = page.form.loadVersions("paper");
  await page.form.loadVersions("fabric");
  late.reject(new Error("obsolete"));
  await first;
  expect(page.form.engine).toBe("fabric");
  expect(page.form.version).toBe("1.20.1");
  expect(page.form.versionError).toBe("");
  await page.form.loadVersions("vanilla");
  expect(page.form.version).toBe("1.21");
});

test("the library completes an installation after the page is gone", async () => {
  const created = Promise.withResolvers<LocalServer>();
  vi.spyOn(local, "create").mockReturnValueOnce(created.promise);
  vi.spyOn(local, "versions").mockResolvedValue(["1.20.1"]);
  await page.form.show();
  await page.form.loadVersions("paper");
  page.form.consent = true;
  page.form.name = server.name;
  const installing = page.form.submit();
  expect(serverLibrary.installing?.name).toBe(server.name);
  page.dispose();
  created.resolve(server);
  await installing;
  expect(serverLibrary.installing).toBeNull();
  expect(serverLibrary.servers).toEqual([server]);
});

test("a failed installation survives navigation and restores settings without accepting the EULA", async () => {
  const draft = {
    name: "Evening",
    engine: "purpur",
    version: "1.20.1",
    port: 25572,
    memoryMb: 4096,
  } as const;
  const failed = Promise.withResolvers<LocalServer>();
  const create = vi
    .spyOn(local, "create")
    .mockReturnValueOnce(failed.promise)
    .mockResolvedValueOnce({ ...server, ...draft });
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4", draft.version]);
  await page.form.show();
  await page.form.loadVersions(draft.engine);
  page.form.chooseVersion(draft.version);
  page.form.name = draft.name;
  page.form.port = draft.port;
  page.form.memoryMb = draft.memoryMb;
  page.form.consent = true;
  const pending = page.form.submit();
  page.dispose();
  failed.reject("interrupted");
  await pending;
  expect(serverLibrary.failure).toEqual({ draft, message: "interrupted" });
  expect(serverLibrary.servers).toHaveLength(0);

  page = new ServersPage();
  await page.form.retryInstallation();
  expect(page.form).toMatchObject({ ...draft, open: true, consent: false });
  await page.form.submit();
  expect(create).toHaveBeenCalledOnce();
  page.form.close();
  await page.form.retryInstallation();
  page.form.consent = true;
  await Promise.all([page.form.submit(), page.form.submit()]);
  expect(create).toHaveBeenCalledTimes(2);
  expect(create).toHaveBeenLastCalledWith({ ...draft, acceptEula: true });
  expect(serverLibrary.failure).toBeNull();
  expect(serverLibrary.servers).toHaveLength(1);
});

test("retry never silently changes an unavailable version, even after a catalog failure", async () => {
  vi.spyOn(local, "versions")
    .mockResolvedValueOnce(["1.20.1"])
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce(["1.21.4"]);
  const create = vi.spyOn(local, "create").mockRejectedValue("interrupted");
  await page.form.show();
  page.form.consent = true;
  await page.form.submit();
  await page.form.retryInstallation();
  expect(page.form.versionError).toBe("offline");
  await page.form.loadVersions(page.form.engine);
  expect(page.form.version).toBe("1.20.1");
  page.form.consent = true;
  await page.form.submit();
  expect(create).toHaveBeenCalledOnce();
  page.form.chooseVersion("1.21.4");
  expect(page.form.canSubmit).toBe(true);
});

test("retrying a downgrade rechecks the current server and requires fresh confirmation", async () => {
  serverLibrary.servers = [server];
  const choices = vi.spyOn(local, "changeChoices").mockResolvedValue({
    versions: ["1.20.1", "1.19.4"],
    older: ["1.19.4"],
  });
  const change = vi.spyOn(local, "change").mockRejectedValue("interrupted");
  vi.spyOn(local, "remove").mockResolvedValue();
  await page.form.change(server, "purpur");
  page.form.chooseVersion("1.19.4");
  page.form.consent = true;
  await page.form.submit();
  expect(serverLibrary.failure?.draft).toEqual({
    id: server.id,
    name: server.name,
    version: "1.19.4",
    engine: "purpur",
  });
  const renamed = { ...server, name: "New" };
  serverLibrary.servers = [renamed];
  await page.form.retryInstallation();
  expect(choices).toHaveBeenCalledTimes(2);
  expect(page.form.changing).toEqual(renamed);
  expect(page.form.version).toBe("1.19.4");
  expect(page.form.downgrade).toBe(true);
  expect(page.form.consent).toBe(false);
  await page.form.submit();
  expect(change).toHaveBeenCalledOnce();
  page.form.close();
  await removeServer(server.id);
  expect(serverLibrary.failure).toBeNull();
  await page.form.retryInstallation();
  expect(page.form.open).toBe(false);
});

test("a late progress event from an earlier attempt cannot overwrite the next stage", async () => {
  vi.mocked(listen).mockResolvedValueOnce(() => {
    throw new Error("window closed");
  });
  vi.spyOn(local, "versions").mockResolvedValue([server.version]);
  const second = Promise.withResolvers<LocalServer>();
  vi.spyOn(local, "create")
    .mockRejectedValueOnce("interrupted")
    .mockReturnValueOnce(second.promise);
  await page.form.show();
  page.form.consent = true;
  await page.form.submit();
  await page.form.retryInstallation();
  page.form.consent = true;
  const pending = page.form.submit();
  const [first, current] = vi.mocked(listen).mock.calls;
  assert.isDefined(first);
  assert.isDefined(current);
  const payload = { stage: "java", bytesDone: 125, bytesTotal: 500, percent: 25 };
  current[1]({ event: current[0], id: 2, payload });
  first[1]({ event: first[0], id: 1, payload: { ...payload, stage: "loader" } });
  expect(serverLibrary.installing?.progress).toEqual(payload);
  for (const stage of ["installer", "libraries"]) {
    const complete = { stage, bytesDone: 500, bytesTotal: 500, percent: 100 };
    current[1]({ event: current[0], id: 2, payload: complete });
    expect(serverLibrary.installing?.progress).toEqual(complete);
  }
  const installing = { stage: "loader", bytesDone: 0, bytesTotal: 0, percent: null };
  current[1]({ event: current[0], id: 2, payload: installing });
  expect(serverLibrary.installing?.progress).toEqual(installing);
  second.resolve(server);
  await pending;
  expect(serverLibrary.failure).toBeNull();
  expect(serverLibrary.installing).toBeNull();
});

test("reopening the delete dialog for the same id ignores an old status check", async () => {
  const old = Promise.withResolvers<Snapshot>();
  vi.mocked(local.console).mockReturnValueOnce(old.promise).mockResolvedValueOnce(running);
  const first = page.confirmRemoval(server);
  page.removalOpen = false;
  await page.confirmRemoval(server);
  page.removalName = server.name;
  old.resolve(stopped);
  await first;
  expect(page.removalStatus).toBe("blocked");
  expect(page.canRemove).toBe(false);
});

test("successful deletion still clears drafts if the page closes during removal", async () => {
  const deleted = Promise.withResolvers<void>();
  vi.spyOn(local, "remove").mockReturnValueOnce(deleted.promise);
  await page.confirmRemoval(server);
  page.removalName = server.name;
  const pending = page.trashServer();
  page.dispose();
  deleted.resolve();
  await pending;
  expect(clearServerEditorState).toHaveBeenCalledWith(server.id);
});

test("settings reach the library even if the edit dialog has been closed", async () => {
  serverLibrary.servers = [server];
  const saved = Promise.withResolvers<LocalServer>();
  vi.spyOn(local, "configure").mockReturnValueOnce(saved.promise);
  page.form.show(server);
  page.form.name = "Renamed";
  const pending = page.form.submit();
  page.form.close();
  page.dispose();
  saved.resolve({ ...server, name: "Renamed" });
  await pending;
  expect(serverLibrary.servers).toEqual([{ ...server, name: "Renamed" }]);
});

test("an earlier save cannot overwrite a later edit of the same server", async () => {
  serverLibrary.servers = [server];
  const old = Promise.withResolvers<LocalServer>();
  vi.spyOn(local, "configure")
    .mockReturnValueOnce(old.promise)
    .mockResolvedValueOnce({ ...server, name: "Latest" });
  page.form.show(server);
  page.form.name = "Previous";
  const pending = page.form.submit();
  page.form.close();
  page.form.show(server);
  page.form.name = "Latest";
  await page.form.submit();
  old.resolve({ ...server, name: "Previous" });
  await pending;
  expect(serverLibrary.servers).toEqual([{ ...server, name: "Latest" }]);
});

test("a late save cannot restore a removed server", async () => {
  serverLibrary.servers = [server];
  const saved = Promise.withResolvers<LocalServer>();
  vi.spyOn(local, "configure").mockReturnValueOnce(saved.promise);
  page.form.show(server);
  const pending = page.form.submit();
  page.form.close();
  serverLibrary.servers = [];
  saved.resolve(server);
  await pending;
  expect(serverLibrary.servers).toEqual([]);
});

test("changing a version keeps the selected server and requires fresh confirmation for a downgrade", async () => {
  const versions = ["1.21.4", "1.20.1", "1.19.4", "1.18.2"];
  vi.spyOn(local, "changeChoices").mockResolvedValue({ versions, older: versions.slice(2) });
  const change = vi.spyOn(local, "change").mockResolvedValue({ ...server, version: "1.18.2" });
  const create = vi.spyOn(local, "create");
  serverLibrary.servers = [server];
  await page.form.change(server);
  expect(page.form.canSubmit).toBe(false);
  page.form.chooseVersion("1.19.4");
  await page.form.submit();
  expect(change).not.toHaveBeenCalled();
  page.form.consent = true;
  page.form.chooseVersion("1.18.2");
  expect(page.form.canSubmit).toBe(false);
  page.form.consent = true;
  await page.form.submit();
  expect(change).toHaveBeenCalledWith(server, "paper", "1.18.2", true);
  expect(create).not.toHaveBeenCalled();
  expect(serverLibrary.servers).toEqual([{ ...server, version: "1.18.2" }]);
});

test("late choices cannot replace the requested server engine or reset the version", async () => {
  const first = Promise.withResolvers<{ versions: string[]; older: string[] }>();
  vi.spyOn(local, "changeChoices")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce({ versions: ["1.21.4", "1.20.1"], older: [] });
  const old = page.form.change(server, "purpur");
  await page.form.loadVersions("quilt");
  first.resolve({ versions: ["1.19.4"], older: ["1.19.4"] });
  await old;
  expect(page.form.engine).toBe("quilt");
  expect(page.form.version).toBe(server.version);
  expect(page.form.downgrade).toBe(false);
});

const known = {
  sha1: addon.sha1,
  source: "modrinth" as const,
  project: "abc",
  title: "Example",
  iconUrl: null,
  version: "1.0",
  update: { id: "release", label: "1.1" },
};

test("refreshing after an external deletion removes only the missing project from the catalog", async () => {
  const other = { ...addon, name: "other.jar", sha1: "xyz" };
  const match = { ...known, sha1: "xyz", project: "other" };
  vi.mocked(local.addons).mockResolvedValueOnce([addon, other]).mockResolvedValueOnce([other]);
  vi.mocked(local.inspect)
    .mockResolvedValueOnce({ matches: [known, match], failed: [] })
    .mockResolvedValueOnce({ matches: [match], failed: [] });
  await page.select("A", "A", "paper");
  expect(page.details.installed.size).toBe(2);
  await page.details.refreshAddons();
  expect(Array.from(page.details.installed.keys())).toEqual(["modrinth:other"]);
});

test("a failed update check keeps installed files but invalidates outdated offers", async () => {
  vi.mocked(local.addons).mockResolvedValue([addon]);
  vi.mocked(local.inspect)
    .mockResolvedValueOnce({ matches: [known], failed: [] })
    .mockRejectedValueOnce("offline")
    .mockResolvedValueOnce({ matches: [known], failed: [] });
  const update = vi.spyOn(local, "updateAddon").mockResolvedValue(addon.sha1);
  await page.select("A", "A", "paper");
  const details = page.details;
  expect(details.updates).toEqual([addon]);
  await details.refreshAddons();
  expect(details.checkError).toBe("offline");
  expect(details.installed.get("modrinth:abc")).toEqual([addon]);
  expect(details.updates).toEqual([]);
  await details.updateAddons([addon]);
  expect(update).not.toHaveBeenCalled();
  await details.refreshAddons();
  expect(details.checkError).toBe("");
  expect(details.updates).toEqual([addon]);
});

test("a check for a closed server cannot attach updates to a second server", async () => {
  const first = Promise.withResolvers<Awaited<ReturnType<typeof local.inspect>>>();
  vi.mocked(local.addons).mockResolvedValue([addon]);
  vi.mocked(local.inspect).mockReturnValueOnce(first.promise);
  await page.select("A", "A", "paper");
  expect(page.details.checking).toBe(true);
  await page.select("B", "B", "fabric");
  first.resolve({ matches: [known], failed: [] });
  await Promise.resolve();
  expect(page.details.updates).toEqual([]);
  expect(page.details.installed.size).toBe(0);
});

test("installed projects persist after reopening and updates use only the selected enabled file", async () => {
  const other = { ...addon, name: "second.jar", sha1: "b", enabled: false };
  vi.mocked(local.addons).mockResolvedValue([addon, other]);
  vi.mocked(local.inspect).mockResolvedValue({
    matches: [known, { ...known, sha1: "b", project: "second" }],
    failed: [],
  });
  const update = vi.spyOn(local, "updateAddon").mockResolvedValue(addon.sha1);
  await page.select("A", "A", "purpur");
  const details = page.details;
  expect(details.installed.has("modrinth:abc")).toBe(true);
  expect(details.updates).toEqual([addon]);
  details.output.phase = "running";
  await details.updateAddons(details.updates);
  details.output.phase = "stopped";
  await details.updateAddons([other]);
  await details.updateAddons([{ ...addon }]);
  expect(update).not.toHaveBeenCalled();
  await details.updateAddons(details.updates);
  expect(update).toHaveBeenCalledExactlyOnceWith("A", addon, known);
});

test("deletion requires an active confirmation for the same file and the same server", async () => {
  vi.mocked(local.addons).mockResolvedValue([addon]);
  const remove = vi.spyOn(local, "removeAddon").mockResolvedValue();
  await page.select("A", "A", "fabric");
  const old = page.details;
  old.askRemove(addon);
  await page.select("B", "B", "fabric");
  await old.removeAddon();
  await page.details.removeAddon();
  expect(remove).not.toHaveBeenCalled();
  page.details.askRemove(addon);
  vi.mocked(local.addons).mockResolvedValue([]);
  await page.details.removeAddon();
  expect(remove).toHaveBeenCalledExactlyOnceWith("B", addon);
  expect(page.details.addons).toHaveLength(0);
});

test("server catalog reuse depends on the server, engine and game version", async () => {
  vi.useFakeTimers();
  const search = vi.spyOn(local, "searchAddons").mockResolvedValue({ hits: [hit], hasMore: false });
  const first = new ServerCatalog();
  first.opened = true;
  const close = first.schedule(server.id, "paper", server.version);
  await vi.runAllTimersAsync();
  close?.();
  const next = new ServerCatalog();
  next.opened = true;
  next.schedule(server.id, "paper", server.version);
  expect(next.hits).toEqual([hit]);
  expect(next.loading).toBe(false);
  expect(search).toHaveBeenCalledOnce();
  next.schedule(server.id, "paper", "1.21.4");
  expect(next.hits).toEqual([]);
  next.schedule(server.id, "fabric", server.version);
  next.schedule("other", "paper", server.version);
  expect(search).toHaveBeenCalledTimes(4);
  await vi.runAllTimersAsync();
});

test("only a fresh compatible Paper server offers the plugin and remembers an opt-out on retry", async () => {
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4", "1.21.4-pre1"]);
  vi.spyOn(local, "paperBuilds").mockResolvedValue([["paper", "1.21.4", "232"]]);
  const create = vi.spyOn(local, "create").mockRejectedValue("interrupted");
  const { form } = page;
  await form.show();
  expect(form.supportsPaper).toBe(false);
  await form.loadVersions("paper");
  expect(form.supportsPaper).toBe(true);
  expect(form.includePaper).toBe(true);
  form.chooseVersion("1.21.4-pre1");
  expect(form.supportsPaper).toBe(false);
  form.chooseVersion("1.21.4");
  form.includePaper = false;
  form.consent = true;
  await form.submit();
  expect(create).toHaveBeenCalledWith(expect.objectContaining({ paperCompletions: false }));
  await form.retryInstallation();
  expect(form.includePaper).toBe(false);
  expect(form.supportsPaper).toBe(true);
  form.includePaper = true;
  form.consent = true;
  await form.submit();
  expect(create).toHaveBeenLastCalledWith(expect.objectContaining({ paperCompletions: true }));
});

test("global opt-out, unsupported engines and unavailable bundles keep normal setup", async () => {
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4"]);
  vi.spyOn(local, "paperBuilds")
    .mockResolvedValueOnce([["paper", "1.21.4", "232"]])
    .mockRejectedValue("missing");
  const { form } = page;
  const previous = settings.installPaperCompletions;
  try {
    settings.installPaperCompletions = false;
    await form.show();
    await form.loadVersions("paper");
    expect(form.includePaper).toBe(false);
    expect(form.supportsPaper).toBe(true);
    await form.loadVersions("purpur");
    expect(form.supportsPaper).toBe(false);
    await form.loadVersions("paper");
    expect(form.supportsPaper).toBe(false);
    form.consent = true;
    expect(form.canSubmit).toBe(true);
  } finally {
    settings.installPaperCompletions = previous;
  }
});

test("import creates an independent server, preserving the original after a failed retry", async () => {
  const support = vi
    .spyOn(local, "paperBuilds")
    .mockResolvedValue([[server.engine, server.version, server.build]]);
  const archive = {
    path: "C:/exports/first.zip",
    name: "First",
    engine: server.engine,
    version: server.version,
    size: 128,
    modified: 321,
  };
  serverLibrary.servers = [server];
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4", server.version]);
  const create = vi
    .spyOn(local, "create")
    .mockRejectedValueOnce("interrupted")
    .mockResolvedValueOnce({ ...server, id: "new", name: "First (2)", port: 25566 });
  const form = page.form;
  await form.importArchive(archive);
  expect(support).not.toHaveBeenCalled();
  expect(form.supportsPaper).toBe(false);
  expect(form).toMatchObject({
    archive,
    editing: undefined,
    port: 25566,
    resolvedName: "First (2)",
    consent: false,
    version: server.version,
    engine: server.engine,
  });
  await form.submit();
  expect(create).not.toHaveBeenCalled();
  form.consent = true;
  form.chooseVersion("1.21.4");
  expect(form.canSubmit).toBe(false);
  form.chooseVersion(server.version);
  await form.submit();
  expect(serverLibrary.servers).toEqual([server]);
  await form.retryInstallation();
  expect(form.consent).toBe(false);
  expect(form.archive).toEqual(archive);
  form.consent = true;
  await form.submit();
  expect(create).toHaveBeenCalledTimes(2);
  expect(create.mock.calls[0]).toEqual(create.mock.calls[1]);
  expect(create).toHaveBeenCalledWith(
    expect.objectContaining({
      name: "First (2)",
      port: 25566,
      acceptEula: true,
      archive,
    }),
  );
  expect(serverLibrary.servers.map((s) => s.id)).toEqual(["A", "new"]);
  await form.show();
  expect(form.archive).toBeUndefined();
  expect(form.consent).toBe(false);
});

test("a plain server ZIP requires picking a version for the selected software", async () => {
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4", "1.20.1"]);
  const form = page.form;
  await form.importArchive({
    path: "C:/test/server.zip",
    name: "World",
    engine: null,
    version: null,
    size: 512,
    modified: null,
  });
  form.consent = true;
  expect(form.canSubmit).toBe(false);
  form.chooseVersion("1.20.1");
  expect(form.canSubmit).toBe(true);
  await form.loadVersions("paper");
  expect(form.version).toBe("");
  expect(form.canSubmit).toBe(false);
  form.chooseVersion("1.21.4");
  expect(form.canSubmit).toBe(true);
});

test("import never falls back to another release when the requested server is unavailable", async () => {
  vi.spyOn(local, "versions").mockResolvedValue(["1.21.4"]);
  const form = page.form;
  await form.importArchive({
    path: "C:/test/server.zip",
    name: "World",
    engine: "fabric",
    version: "1.20.1",
    size: 512,
    modified: null,
  });
  form.consent = true;
  expect(form.version).toBe("1.20.1");
  expect(form.canSubmit).toBe(false);
});

function setupPlugin() {
  const values = new Map<string, string>();
  vi.stubGlobal("window", {
    localStorage: {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => values.set(key, value),
      removeItem: (key: string) => values.delete(key),
    },
  });
  const targets = vi.spyOn(local, "paperBuilds").mockResolvedValue([
    ["paper", "1.21.4", "232"],
    ["purpur", "1.21.4", "2416"],
  ]);
  const install = vi.spyOn(local, "installPaper").mockResolvedValue(undefined);
  const start = vi.spyOn(local, "start").mockResolvedValue(undefined);
  const plugin = { ...addon, name: "SeleneCompletions.jar" };
  const select = (id = "A") => page.select(id, id, "paper", "1.21.4", "232");
  return { values, targets, install, start, plugin, select };
}

test("setup is offered only on the exact server builds shipped by the launcher", async () => {
  const { targets, install, select } = setupPlugin();
  await page.select("A", "A", "fabric", "1.21.4", "232");
  expect(targets).not.toHaveBeenCalled();
  expect(page.details.paperReady).toBe(false);
  await page.select("A", "A", "purpur", "1.21.4", "232");
  expect(page.details.paperReady).toBe(false);
  await page.select("A", "A", "purpur", "1.21.4", "2416");
  expect(page.details.paperReady).toBe(true);
  await select();
  expect(page.details.paperReady).toBe(true);
  expect(page.details.paperAction).toBe("install");
  page.details.setPaperAutomatic(true);
  expect(page.details.paper.automatic).toBe(false);
  expect(install).not.toHaveBeenCalled();
});

test("setup runs on confirmation and grants suggestions only to that server", async () => {
  const { select, install, plugin, start } = setupPlugin();
  await select();
  await page.details.confirmPaper("enable", false);
  expect(install).not.toHaveBeenCalled();
  vi.mocked(local.addons).mockResolvedValue([plugin]);
  await page.details.confirmPaper("install", false);
  expect(install).toHaveBeenCalledWith("A", ["paper", "1.21.4", "232"], "install");
  expect(start).not.toHaveBeenCalled();
  expect(page.details.paperAction).toBeUndefined();
  expect(page.details.paper.automatic).toBe(true);
  await select("B");
  expect(page.details.paper.automatic).toBe(false);
  await select();
  expect(page.details.paper.automatic).toBe(true);
  vi.spyOn(local, "enable").mockResolvedValue(undefined);
  await page.details.toggleAddon(plugin);
  expect(page.details.paperAction).toBe("enable");
  expect(page.details.paper.automatic).toBe(false);
  await page.details.confirmPaper("enable", false);
  expect(install).toHaveBeenLastCalledWith("A", ["paper", "1.21.4", "232"], "enable");
  expect(page.details.paper.automatic).toBe(true);
});

test("a running server is never interrupted and a queued setup can be cancelled", async () => {
  const { select, install, start } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select();
  await page.details.confirmPaper("install", false);
  expect(page.details.paperScheduled).toBeUndefined();
  await page.details.confirmPaper("install", true);
  expect(page.details.paperScheduled).toBe("install");
  expect(page.details.paper.automatic).toBe(false);
  expect(install).not.toHaveBeenCalled();
  expect(start).not.toHaveBeenCalled();
  await select();
  expect(page.details.paperScheduled).toBe("install");
  page.details.setPaperAutomatic(false);
  vi.mocked(local.console).mockResolvedValue(stopped);
  await select();
  await page.details.start();
  expect(install).not.toHaveBeenCalled();
  expect(start).toHaveBeenCalledWith("A");
});

test("a queued setup is consumed before start, never repeated after failure and never blocks start", async () => {
  const { select, install, start } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select();
  await page.details.confirmPaper("install", true);
  vi.mocked(local.console).mockResolvedValue(stopped);
  await page.select("A", "A", "paper", "1.21.4", "233");
  expect(page.details.paperScheduled).toBeUndefined();
  await select();
  install.mockRejectedValueOnce("conflict");
  await page.details.start();
  expect(install).toHaveBeenCalledExactlyOnceWith("A", ["paper", "1.21.4", "232"], "install");
  expect(install).toHaveBeenCalledBefore(start);
  expect(start).toHaveBeenCalledOnce();
  expect(page.details.paperIssue).toBe("paperSetupFailed");
  expect(page.details.paper.automatic).toBe(false);
  await select();
  await page.details.start();
  expect(install).toHaveBeenCalledTimes(1);
  expect(start).toHaveBeenCalledTimes(2);
});

test("confirmed setup for a live server survives navigation and enables sharing only on success", async () => {
  const { select, install, start, plugin } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select();
  await page.details.confirmPaper("install", true);
  vi.mocked(local.console).mockResolvedValue(stopped);
  await select("B");
  expect(page.details.paperScheduled).toBeUndefined();
  await select();
  vi.mocked(local.addons).mockResolvedValue([plugin]);
  await page.details.start();
  expect(install).toHaveBeenCalledBefore(start);
  expect(page.details.paper.automatic).toBe(true);
  expect(page.details.paperScheduled).toBeUndefined();
  expect(page.details.paperIssue).toBeUndefined();
  expect(page.details.paperAction).toBeUndefined();
});

test("failure to read or persist an installation choice cannot authorize a future action", async () => {
  const { select, install } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select();
  vi.stubGlobal("window", {
    get localStorage() {
      throw new Error("not available");
    },
  });
  await page.details.confirmPaper("install", true);
  expect(page.details.paperIssue).toBe("paperSaveFailed");
  expect(page.details.paperScheduled).toBeUndefined();
  vi.mocked(local.console).mockResolvedValue(stopped);
  await select();
  await page.details.start();
  expect(install).not.toHaveBeenCalled();
  expect(page.details.paper.automatic).toBe(false);
});

test("a failed opt-out write cannot silently restore automatic drafts on navigation", async () => {
  const { select, plugin } = setupPlugin();
  vi.mocked(local.addons).mockResolvedValue([plugin]);
  await select("permission");
  page.details.setPaperAutomatic(true);
  expect(page.details.paper.automatic).toBe(true);
  const remove = vi.spyOn(window.localStorage, "removeItem").mockImplementation(() => {
    throw new Error("storage unavailable");
  });
  page.details.setPaperAutomatic(false);
  expect(page.details.paperIssue).toBe("paperSaveFailed");
  expect(page.details.paper.automatic).toBe(false);
  await select("B");
  await select("permission");
  expect(page.details.paper.automatic).toBe(false);
  remove.mockRestore();
  page.details.setPaperAutomatic(true);
  expect(page.details.paper.automatic).toBe(true);
  page.details.setPaperAutomatic(false);
});

test("cancelled setup is not retried if the local store refused to clear it", async () => {
  const { select, start, install } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select("cancelled");
  await page.details.confirmPaper("install", true);
  expect(page.details.paperScheduled).toBe("install");
  const remove = vi.spyOn(window.localStorage, "removeItem").mockImplementation(() => {
    throw new Error("storage unavailable");
  });
  page.details.setPaperAutomatic(false);
  expect(page.details.paperIssue).toBe("paperSaveFailed");
  remove.mockRestore();
  vi.mocked(local.console).mockResolvedValue(stopped);
  await select("cancelled");
  await page.details.start();
  expect(install).not.toHaveBeenCalled();
  expect(start).toHaveBeenCalledOnce();
  expect(page.details.paper.automatic).toBe(false);
});

test("a queued setup does not wait for unrelated plugins to finish re-indexing", async () => {
  const { select, plugin, install, start } = setupPlugin();
  vi.mocked(local.console).mockResolvedValue(running);
  await select("reindex");
  await page.details.confirmPaper("install", true);
  vi.mocked(local.console).mockResolvedValue(stopped);
  await select("reindex");
  const files = Promise.withResolvers<(typeof plugin)[]>();
  vi.mocked(local.addons).mockReturnValueOnce(files.promise);
  const launch = page.details.start();
  try {
    await vi.waitFor(() => expect(start).toHaveBeenCalledOnce(), { timeout: 500 });
    expect(install).toHaveBeenCalledBefore(start);
  } finally {
    files.resolve([plugin]);
    await launch;
  }
});

test("server dependencies reserve rows and require only one decision even if lookup later fails", async () => {
  const first = Promise.withResolvers<string>();
  const install = vi
    .spyOn(local, "install")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValue("two");
  const shared = { ...hit, id: "456", title: "Library" };
  const second = { ...hit, id: "789", title: "Second" };
  const dep = { ...addon, name: "library.jar", sha1: "lib" };
  vi.mocked(local.previewAddon).mockImplementation(async (_server, project, queued) => ({
    ticket: queued ? null : Number(project.id),
    mods: [
      {
        project,
        kind: "mod",
        title: project.id,
        sha1: project.id === hit.id ? addon.sha1 : "two",
        requested: true,
      },
      ...(queued || project.id === hit.id
        ? [
            {
              project: shared,
              kind: "mod" as const,
              title: shared.title,
              sha1: dep.sha1,
              requested: false,
            },
          ]
        : []),
    ],
    manual: [],
  }));
  await page.select("A", "A", "paper");
  const details = page.details;
  details.catalog.hits = [hit, shared, second];
  vi.mocked(local.addons).mockResolvedValue([addon, dep]);
  vi.mocked(local.inspect).mockRejectedValue("offline");
  await details.installAddon(hit);
  expect(details.installs.preview?.mods[1]?.title).toBe("Library");
  const started = details.installs.install();
  await details.installAddon(shared);
  expect(details.installs.status(shared)).toBe("busy");
  expect(details.installs.dependencyOf(shared)).toBe(hit.title);
  await details.installAddon(second);
  expect(details.installs.preview).toBeNull();
  expect(details.installs.status(second)).toBe("queued");
  expect(vi.mocked(local.previewAddon).mock.calls.map(([, , files]) => files)).toEqual([null, []]);
  first.resolve(addon.sha1);
  await started;
  await details.installAddon(shared);
  expect(vi.mocked(local.previewAddon).mock.calls[2]?.[2]).toBeNull();
  expect(details.installed.get("curseforge:456")).toEqual([dep]);
  expect(install.mock.calls).toEqual([
    ["A", "123", "curseforge", 123],
    ["A", "789", "curseforge", 789],
  ]);
});

test("a server burst with known files checks for remote updates only once", async () => {
  const first = Promise.withResolvers<string>();
  const install = vi
    .spyOn(local, "install")
    .mockReturnValueOnce(first.promise)
    .mockResolvedValue("next");
  const second = { ...hit, id: "456" };
  const last = { ...addon, sha1: "next", name: "next.jar" };
  await page.select("A", "A", "paper");
  const details = page.details;
  details.catalog.hits = [hit, second];
  vi.mocked(local.addons).mockResolvedValueOnce([addon]).mockResolvedValueOnce([addon, last]);
  const start = details.installAddon(hit);
  void details.installAddon(second);
  await vi.waitFor(() => expect(details.installs.status(second)).toBe("queued"));
  first.resolve(addon.sha1);
  await start;
  expect(install).toHaveBeenCalledTimes(2);
  expect(local.inspect).toHaveBeenCalledExactlyOnceWith("A", [addon, last]);
  expect(details.installed.has("curseforge:123")).toBe(true);
  expect(details.installed.has("curseforge:456")).toBe(true);
});
