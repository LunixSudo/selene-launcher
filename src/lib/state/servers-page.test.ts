import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { CatalogHit, CatalogPage } from "#lib/api.ts";
import { type Addon, type LocalServer, local, type Snapshot } from "#lib/local-servers.ts";
import { clearServerEditorState } from "./server-editor.svelte.ts";
import { serverLibrary } from "./server-library.svelte.ts";
import { ServersPage } from "./servers-page.svelte.ts";

vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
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
const stopped: Snapshot = { phase: "stopped", lines: [], end: 0 };
const running: Snapshot = { phase: "running", lines: ["online"], end: 1 };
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
  page = new ServersPage();
  serverLibrary.servers = [];
  serverLibrary.installError = "";
  vi.spyOn(local, "console").mockResolvedValue(stopped);
  vi.spyOn(local, "addons").mockResolvedValue([]);
  vi.spyOn(local, "inspect").mockResolvedValue({ matches: [], failed: [] });
  vi.spyOn(local, "memoryLimit").mockResolvedValue(8192);
});

afterEach(() => {
  page.dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

test("returning to A ignores the first console reply and its polling timer", async () => {
  vi.useFakeTimers();
  const old = Promise.withResolvers<Snapshot>();
  vi.mocked(local.console).mockReturnValueOnce(old.promise);
  const first = page.select("A", "A", "vanilla");
  await page.select("B", "B", "vanilla");
  await page.select("A", "A", "vanilla");
  old.resolve(running);
  await first;
  await vi.advanceTimersByTimeAsync(2000);
  expect(local.console).toHaveBeenCalledTimes(3);
  expect(page.details.lines).toEqual([]);
  expect(page.details.running).toBe(false);
  expect(local.addons).not.toHaveBeenCalled();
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
  expect(catalog.schedule("A")).toBeUndefined();
  expect(search).not.toHaveBeenCalled();
  details.tab = "catalog";
  const dispose = catalog.schedule("A");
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
  const dispose = catalog.schedule("A");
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
  expect(catalog.schedule("A")).toBeUndefined();
  expect(search).not.toHaveBeenCalled();
  page.details.tab = "catalog";
  const stop = catalog.schedule("A");
  expect(search).toHaveBeenCalledWith("A", "modrinth", "", 0, undefined);
  stop?.();
  catalog.source = "curseforge";
  const second = catalog.schedule("A");
  await vi.waitFor(() => expect(catalog.hits).toEqual([hit]));
  first.reject(new Error("network"));
  await Promise.resolve();
  expect(catalog.hits).toEqual([hit]);
  expect(catalog.error).toBe("");
  second?.();
  const end = catalog.schedule("A");
  end?.();
  late.resolve({ hits: [hit], hasMore: true });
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
  const stop = catalog.schedule("A", true);
  expect(search).toHaveBeenLastCalledWith("A", "modrinth", "", 0, "paper");
  stop?.();
  catalog.preview = "fabric";
  catalog.source = "curseforge";
  const end = catalog.schedule("A", true);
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
  details.phase = "running";
  await details.installAddon(hit);
  details.phase = "stopped";
  await details.installAddon({ ...hit, source: "modrinth" });
  expect(install).not.toHaveBeenCalled();
  vi.mocked(local.addons).mockResolvedValueOnce([addon]);
  const installing = details.installAddon(hit);
  void details.installAddon(hit);
  expect(details.catalog.installing).toBe("curseforge:123");
  expect(install).toHaveBeenCalledWith("A", "123", "curseforge");
  action.resolve(addon.sha1);
  await installing;
  await details.installAddon(hit);
  expect(install).toHaveBeenCalledTimes(1);
  expect(details.installed.has("curseforge:123")).toBe(true);
  expect(details.catalog.installing).toBeUndefined();
  expect(details.addons).toEqual([addon]);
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
  expect(details.error).toBe("incompatibleAddon");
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
  if (!files) throw new Error("Missing file");
  details.askRemove(files[0]);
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
  expect(details.addons[0].enabled).toBe(false);
  expect(enable).toHaveBeenCalledWith("A", addon, false);
  pending.reject("staleAddon");
  await change;
  expect(details.error).toBe("staleAddon");
  expect(details.addons[0]).toBe(addon);
  await details.toggleAddon(addon);
  expect(details.addons[0].enabled).toBe(false);
  expect(local.addons).toHaveBeenCalledTimes(1);
  expect(local.inspect).toHaveBeenCalledTimes(1);
});

test("the initial addon read cannot overwrite a more recent toggle for the same server", async () => {
  const old = Promise.withResolvers<Addon[]>();
  vi.mocked(local.addons).mockReturnValueOnce(old.promise).mockResolvedValueOnce([addon]);
  vi.spyOn(local, "enable").mockResolvedValue();
  const opening = page.select("A", "A", "paper");
  const previous = { ...addon, enabled: false };
  page.details.addons = [previous];
  await page.details.toggleAddon(previous);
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
    .mockResolvedValueOnce({ phase: "running", lines: ["done"], end: 2 });
  vi.spyOn(local, "command").mockResolvedValue();
  await page.select("A", "A", "vanilla");
  await vi.advanceTimersByTimeAsync(1000);
  page.details.command = "list";
  await page.details.sendCommand();
  poll.reject(new Error("late"));
  await vi.advanceTimersByTimeAsync(0);
  expect(page.details.lines).toEqual(["online", "done"]);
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
  expect(serverLibrary.servers[0].name).toBe("Renamed");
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
  expect(serverLibrary.servers[0].name).toBe("Latest");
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
  expect(serverLibrary.servers).toHaveLength(1);
  expect(serverLibrary.servers[0].version).toBe("1.18.2");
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
  details.phase = "running";
  await details.updateAddons(details.updates);
  details.phase = "stopped";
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
