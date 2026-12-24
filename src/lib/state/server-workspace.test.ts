import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ServerWorkspace } from "./server-workspace.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({}) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/i18n/local-servers.ts", async (original) => ({
  ...(await original<typeof import("#lib/i18n/local-servers.ts")>()),
  serverText: String,
}));

let workspace: ServerWorkspace;
let running: boolean;
let unmount: () => void;
let id = 0;

beforeEach(() => {
  vi.useFakeTimers();
  running = false;
  id++;
  workspace = new ServerWorkspace(() => ({ id: String(id), expanded: true, running }));
  vi.spyOn(workspace.session, "attach").mockImplementation((acquire) => {
    workspace.session.writable = true;
    acquire();
    return () => {};
  });
  vi.spyOn(workspace.session, "flush").mockResolvedValue();
  unmount = workspace.mount();
});

afterEach(() => {
  unmount();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.mocked(invoke).mockReset();
});

async function confirm() {
  const request = workspace.pending;
  if (!request) throw new Error("Missing confirmation");
  await workspace.confirm(request.action);
}

test("manual backups respect the server state and coalesce repeated clicks", async () => {
  running = true;
  await workspace.createCopy();
  expect(invoke).not.toHaveBeenCalled();
  running = false;
  const pending = Promise.withResolvers<void>();
  const copy = {
    id: "snapshot-manual-A",
    engine: "paper",
    version: "1.21.4",
    timestamp: 100,
    manual: true,
  };
  vi.mocked(invoke).mockReturnValueOnce(pending.promise).mockResolvedValueOnce([copy]);
  const first = workspace.createCopy();
  await workspace.createCopy();
  expect(vi.mocked(invoke).mock.calls).toEqual([["create_server_snapshot", { id: String(id) }]]);
  pending.resolve();
  await first;
  expect(workspace.copies).toEqual([copy]);
  expect(workspace.busy).toBe(false);
  expect(workspace.status).toBe("workbench.backupCreated");
});

test("incomplete backups are visible but have no restore or trash action", () => {
  const copy = { id: "snapshot-A", engine: null, version: null, timestamp: 100, manual: false };
  workspace.copies = [copy];
  workspace.askDeleteCopy(copy, "snapshot-A");
  workspace.askRestoreCopy(copy, copy.id);
  expect(workspace.pending).toBeNull();
  expect(workspace.confirming).toBe(false);
  expect(workspace.copies).toEqual([copy]);
  expect(invoke).not.toHaveBeenCalled();
});

test("restoring rechecks the list and the running state after confirmation", async () => {
  const copy = {
    id: "snapshot-A",
    engine: "paper" as const,
    version: "1.21.4",
    timestamp: 100,
    manual: false,
  };
  workspace.copies = [copy];
  workspace.askRestoreCopy(copy, "Paper");
  workspace.copies = [];
  await confirm();
  expect(invoke).not.toHaveBeenCalled();
  workspace.copies = [copy];
  workspace.askRestoreCopy(copy, "Paper");
  running = true;
  await confirm();
  expect(invoke).not.toHaveBeenCalled();
  expect(workspace.error).not.toBe("");
});

test("a snapshot can only move to trash if it is still listed and the server is stopped", async () => {
  const copy = {
    id: "snapshot-A",
    engine: "paper" as const,
    version: "1.21.4",
    timestamp: 100,
    manual: false,
  };
  const other = { ...copy, id: "snapshot-B" };
  workspace.copies = [copy, other];
  workspace.askDeleteCopy(copy, "Paper");
  workspace.copies = [other];
  await confirm();
  expect(invoke).not.toHaveBeenCalled();
  workspace.copies = [copy, other];
  workspace.askDeleteCopy(copy, "Paper");
  running = true;
  await confirm();
  expect(invoke).not.toHaveBeenCalled();
  running = false;
  workspace.askDeleteCopy(copy, "Paper");
  vi.mocked(invoke).mockRejectedValueOnce("io");
  await confirm();
  expect(workspace.copies).toEqual([copy, other]);
  expect(workspace.error).not.toBe("");
  await confirm();
  expect(invoke).toHaveBeenLastCalledWith("delete_server_snapshot", {
    id: String(id),
    snapshot: copy.id,
  });
  expect(workspace.copies).toEqual([other]);
});

test("opening nested files reveals their folders and an earlier read cannot replace the active tab", async () => {
  const first = Promise.withResolvers<string>();
  vi.mocked(invoke).mockReturnValueOnce(first.promise).mockResolvedValueOnce("bar");
  const pending = workspace.openFile("a.txt");
  await workspace.openFile("lib/src/main.ts");
  expect(workspace.openedFolders.has("lib")).toBe(true);
  expect(workspace.openedFolders.has("lib/src")).toBe(true);
  expect(workspace.loadingFile).toBe(false);
  first.reject(new Error("obsolete"));
  await pending;
  expect(workspace.file?.text).toBe("bar");
  expect(workspace.error).toBe("");
  expect(workspace.session.tabs).toEqual(["a.txt", "lib/src/main.ts"]);
});

test("reselecting a file retains the document, refreshing it blocks stale edits until disk is read", async () => {
  const refresh = Promise.withResolvers<string>();
  vi.mocked(invoke).mockResolvedValueOnce("first").mockReturnValueOnce(refresh.promise);
  await workspace.openFile("a.txt");
  const current = workspace.file;
  await workspace.openFile("a.txt");
  expect(vi.mocked(invoke)).toHaveBeenCalledTimes(1);
  const updated = workspace.openFile("a.txt", true);
  expect(workspace.file).toBe(current);
  expect(workspace.readOnly).toBe(true);
  workspace.edit("stale");
  refresh.resolve("second");
  await updated;
  expect(workspace.file?.text).toBe("second");
  expect(workspace.readOnly).toBe(false);
  expect(workspace.dirty).toBe(false);
});

test("the worlds panel does not load a hidden editor tab or forget its selection", async () => {
  vi.mocked(invoke).mockResolvedValueOnce("text").mockRejectedValueOnce("removed file");
  await workspace.openFile("config.yml");
  unmount();
  workspace = new ServerWorkspace(() => ({ id: String(id), worlds: true, running }));
  unmount = workspace.mount();
  expect(workspace.session.selected).toBe("config.yml");
  expect(workspace.readOnly).toBe(false);
  expect(invoke).toHaveBeenCalledTimes(1);
});

test("leaving the server while drafts flush cancels opening the native editor", async () => {
  const pending = Promise.withResolvers<void>();
  vi.spyOn(workspace.session, "finish").mockReturnValueOnce(pending.promise);
  const opening = workspace.openEditor("file.md", true);
  unmount();
  pending.resolve();
  await opening;
  expect(invoke).not.toHaveBeenCalled();
});

test("refreshing the document leaves a separately selected folder open", async () => {
  vi.mocked(invoke).mockResolvedValue("text");
  await workspace.openFile("src/app.js");
  workspace.toggleFolder("src");
  workspace.toggleFolder("resources");
  await workspace.openFile("src/app.js", true);
  expect(workspace.folder).toBe("resources");
  expect(workspace.openedFolders.has("src")).toBe(false);
  expect(workspace.openedFolders.has("resources")).toBe(true);
});

test("saving the active tab preserves the disk signature, line endings and the other draft", async () => {
  const original = "\uFEFFfirst\r\nsecond\r\n";
  vi.mocked(invoke).mockResolvedValueOnce(original).mockResolvedValueOnce("next");
  await workspace.openFile("a.txt");
  const view = workspace.tabView("a.txt");
  expect(workspace.file?.text).toBe("first\nsecond\n");
  expect(workspace.eol).toBe("CRLF");
  workspace.edit("new\nfirst\nsecond\n");
  await workspace.openFile("b.txt");
  workspace.edit("other draft");
  await workspace.openFile("a.txt");
  expect(workspace.tabView("a.txt")).toBe(view);
  await workspace.saveFile();
  expect(invoke).toHaveBeenLastCalledWith("server_write_text", {
    id: String(id),
    path: "a.txt",
    original,
    text: "\uFEFFnew\r\nfirst\r\nsecond\r\n",
  });
  expect(workspace.status).toBe("workbench.saved");
  expect(workspace.drafts.has("a.txt")).toBe(false);
  expect(workspace.drafts.get("b.txt")?.text).toBe("other draft");
});

test("a server that is running cannot be edited or saved", async () => {
  running = true;
  vi.mocked(invoke).mockResolvedValueOnce("text");
  await workspace.openFile("config.yml");
  workspace.edit("new");
  workspace.beginCreate();
  await workspace.saveFile();
  expect(workspace.file?.text).toBe("text");
  expect(workspace.creating).toBe(false);
  expect(invoke).toHaveBeenCalledTimes(1);
});

test("a failed native filename check never creates a local draft", async () => {
  vi.mocked(invoke).mockRejectedValueOnce({
    kind: "core",
    serverCode: "invalidPath",
    message: "test",
  });
  workspace.beginCreate();
  workspace.name = "server.jar";
  await workspace.createFile();
  expect(invoke).toHaveBeenCalledWith("server_validate_new_file", {
    id: String(id),
    path: "server.jar",
  });
  expect(workspace.nameError).toBe("workbench.invalidPath");
  expect(workspace.drafts.size).toBe(0);
  expect(workspace.session.tabs).toEqual([]);
});

test("discarding a new file removes its uncommitted tab and restores a neighbouring file", async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce("a")
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce("a");
  await workspace.openFile("scripts/a.py");
  workspace.beginCreate();
  workspace.name = "new.rs";
  await workspace.createFile();
  expect(workspace.file?.path).toBe("scripts/new.rs");
  workspace.discard();
  await confirm();
  expect(workspace.file?.path).toBe("scripts/a.py");
  expect(workspace.drafts.size).toBe(0);
  expect(workspace.session.tabs).toEqual(["scripts/a.py"]);
});

test("closing the create dialog ignores a late result of native validation", async () => {
  const result = Promise.withResolvers<void>();
  vi.mocked(invoke).mockReturnValueOnce(result.promise);
  workspace.beginCreate();
  workspace.name = "new.py";
  const validating = workspace.createFile();
  workspace.creating = false;
  result.resolve();
  await validating;
  expect(workspace.file).toBeNull();
  expect(workspace.drafts.size).toBe(0);
});

test("a save conflict and a failed reload keep the local draft intact", async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce("disk")
    .mockRejectedValueOnce({ kind: "core", serverCode: "editConflict", message: "test" })
    .mockRejectedValueOnce({ kind: "core", serverCode: "io", message: "test" });
  await workspace.openFile("file.md");
  workspace.edit("local");
  await workspace.saveFile();
  expect(workspace.error).toBe("workbench.editConflict");
  workspace.discard();
  await confirm();
  expect(workspace.error).toBe("errors.io");
  expect(workspace.file?.text).toBe("local");
  expect(workspace.dirty).toBe(true);
});

test("discarding after a slow reload preserves a draft replaced during that read", async () => {
  const pending = Promise.withResolvers<string>();
  vi.mocked(invoke).mockResolvedValueOnce("disk").mockReturnValueOnce(pending.promise);
  await workspace.openFile("file.md");
  workspace.edit("local");
  workspace.discard();
  const discarding = confirm();
  workspace.session.update("file.md", { path: "file.md", text: "newer", original: "disk" });
  pending.resolve("disk");
  await discarding;
  expect(workspace.file?.text).toBe("newer");
  expect(workspace.dirty).toBe(true);
  expect(workspace.session.flush).not.toHaveBeenCalled();
});

test("losing draft storage does not silently discard the tab being closed", async () => {
  vi.mocked(invoke).mockResolvedValueOnce("disk");
  await workspace.openFile("file.md");
  workspace.edit("local");
  workspace.closeTab("file.md");
  vi.mocked(workspace.session.flush).mockRejectedValueOnce(new Error("full"));
  await confirm();
  expect(workspace.session.tabs).toEqual(["file.md"]);
  expect(workspace.file?.text).toBe("local");
  expect(workspace.dirty).toBe(true);
});

test("a close confirmation cannot discard a newer draft from the other window", async () => {
  vi.mocked(invoke).mockResolvedValueOnce("disk");
  await workspace.openFile("file.md");
  workspace.edit("local");
  workspace.closeTab("file.md");
  workspace.session.update("file.md", { path: "file.md", text: "other", original: "disk" });
  await confirm();
  expect(workspace.session.tabs).toEqual(["file.md"]);
  expect(workspace.file?.text).toBe("other");
});

test.each([true, false])(
  "a newer draft survives closing the tab during a flush (failed = %s)",
  async (failed) => {
    vi.mocked(invoke).mockResolvedValueOnce("disk");
    await workspace.openFile("file.md");
    workspace.edit("local");
    const pending = Promise.withResolvers<void>();
    vi.mocked(workspace.session.flush).mockReturnValueOnce(pending.promise);
    workspace.closeTab("file.md");
    const closing = confirm();
    workspace.session.update("file.md", { path: "file.md", text: "newer", original: "disk" });
    if (failed) pending.reject(new Error("full"));
    else pending.resolve();
    await closing;
    expect(workspace.session.tabs).toEqual(["file.md"]);
    expect(workspace.file?.text).toBe("newer");
  },
);

test("closing the final tab while loading ignores the in-flight response", async () => {
  const result = Promise.withResolvers<string>();
  vi.mocked(invoke).mockReturnValueOnce(result.promise);
  const opening = workspace.openFile("last.md");
  workspace.closeTab("last.md");
  result.resolve("file");
  await opening;
  expect(workspace.file).toBeNull();
  expect(workspace.loadingFile).toBe(false);
  expect(workspace.session.selected).toBe("");
});
