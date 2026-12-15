import { afterEach, beforeEach, expect, test, vi } from "vitest";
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
const addon: Addon = { name: "example.jar", enabled: true };

let page: ServersPage;

beforeEach(() => {
  page = new ServersPage();
  serverLibrary.servers = [];
  serverLibrary.installError = "";
  vi.spyOn(local, "console").mockResolvedValue(stopped);
  vi.spyOn(local, "addons").mockResolvedValue([]);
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
  vi.spyOn(local, "install").mockResolvedValue();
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

test("the initial addon read cannot overwrite a more recent toggle for the same server", async () => {
  const old = Promise.withResolvers<Addon[]>();
  vi.mocked(local.addons).mockReturnValueOnce(old.promise).mockResolvedValueOnce([addon]);
  vi.spyOn(local, "enable").mockResolvedValue();
  const opening = page.select("A", "A", "paper");
  await page.details.toggleAddon({ ...addon, enabled: false });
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
  const task = Promise.withResolvers<void>();
  vi.spyOn(local, "install").mockReturnValueOnce(task.promise);
  await page.select("A", "A", "paper");
  page.details.project = "example";
  const pending = page.details.installAddon();
  page.dispose();
  task.resolve();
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
