import { beforeEach, expect, test, vi } from "vitest";
import { api, type World, type WorldBackup } from "#lib/api.ts";
import { InstanceWorlds } from "./instance-worlds.svelte.ts";
import { backupFormatter, WorldListState, worldTitle } from "./world-list.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({
  t: (key: string, values?: { folder: string }) => values?.folder ?? key,
  locale: () => "en",
}));
vi.mock("#lib/api.ts", () => ({
  api: {
    worlds: vi.fn(),
    worldBackups: vi.fn(),
    restoreWorld: vi.fn(),
    backUpWorld: vi.fn(),
    renameWorld: vi.fn(),
    deleteWorld: vi.fn(),
    deleteWorldBackup: vi.fn(),
    openWorldFolder: vi.fn(),
  },
}));

const home: World = {
  revision: "a1",
  name: "Home",
  folder: "Home",
  lastPlayed: null,
  icon: null,
  gameMode: null,
};
const backup: WorldBackup = { file: "Home.zip", size: 125, modified: null };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.worlds).mockResolvedValue([home]);
  vi.mocked(api.worldBackups).mockResolvedValue([backup]);
  vi.mocked(api.renameWorld).mockResolvedValue("Castle");
});

test("a missing or invalid backup date still shows the size", () => {
  const format = backupFormatter();
  expect(format({ ...backup, modified: "unknown" })).toBe(format(backup));
  expect(format(backup)).toContain("125");
});

test("a late list error cannot hide newer saves and a failed reload clears old rows", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), false);
  const old = Promise.withResolvers<World[]>();
  vi.mocked(api.worlds).mockReturnValueOnce(old.promise);
  const pending = list.load();
  await list.load();
  old.reject("old error");
  await pending;
  expect(list.worlds).toEqual([home]);
  expect(list.loadError).toBe("");
  vi.mocked(api.worlds).mockRejectedValueOnce("unavailable");
  await list.load();
  expect(list.worlds).toBeNull();
  expect(list.loadError).toBe("unavailable");
  await list.backUp(home);
  expect(api.backUpWorld).not.toHaveBeenCalled();
  await list.load();
  expect(list.loadError).toBe("");
});

test("deleting an archive requires a current selection and preserves the other backups", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), false);
  const next = { ...backup, file: "next.zip" };
  vi.mocked(api.worldBackups).mockResolvedValue([backup, next]);
  await list.showBackups();
  list.askDeleteBackup(backup);
  list.deleteBackupOpen = false;
  await list.removeBackup();
  list.askDeleteBackup({ ...backup });
  await list.removeBackup();
  expect(api.deleteWorldBackup).not.toHaveBeenCalled();
  list.askDeleteBackup(backup);
  await list.restore();
  expect(api.restoreWorld).not.toHaveBeenCalled();
  await list.removeBackup();
  expect(api.deleteWorldBackup).toHaveBeenCalledExactlyOnceWith("one", backup);
  expect(list.file).toBe(next.file);
  expect(list.backups).toEqual([next]);
  list.askDeleteBackup(next);
  vi.mocked(api.deleteWorldBackup).mockRejectedValueOnce("denied");
  await expect(list.removeBackup()).rejects.toBe("denied");
  expect(list.deleteBackupOpen).toBe(true);
  expect(list.backups).toEqual([next]);
});

test("dialogs from a previous instance cannot change a world with the same folder", async () => {
  const previous = new WorldListState(new InstanceWorlds("one"), false);
  const stop = previous.connect();
  await previous.load();
  previous.askDelete(home);
  previous.askRename(home);
  await previous.showBackups();
  stop();
  const next = new WorldListState(new InstanceWorlds("two"), false);
  await next.load();
  await previous.remove(home);
  await previous.rename();
  await previous.restore();
  await next.remove(home);
  expect(api.deleteWorld).not.toHaveBeenCalled();
  expect(api.renameWorld).not.toHaveBeenCalled();
  expect(api.restoreWorld).not.toHaveBeenCalled();
  expect(next.backupsOpen || next.confirming || next.renameOpen).toBe(false);
});

test("reopening backups ignores an older response and retry only allows a listed file", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), false);
  const slow = Promise.withResolvers<WorldBackup[]>();
  vi.mocked(api.worldBackups).mockReturnValueOnce(slow.promise).mockRejectedValueOnce("locked");
  const pending = list.showBackups();
  list.backupsOpen = false;
  await list.showBackups();
  slow.resolve([backup]);
  await pending;
  expect(list.backupError).toBe("locked");
  expect(list.backups).toBeNull();
  await list.showBackups();
  expect(list.file).toBe(backup.file);
  list.file = "missing.zip";
  await list.restore();
  expect(api.restoreWorld).not.toHaveBeenCalled();
});

test("a failed restore can be retried once without replacing the original", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), false);
  await list.load();
  await list.showBackups();
  const copy = Promise.withResolvers<string>();
  vi.mocked(api.restoreWorld).mockRejectedValueOnce("broken").mockReturnValueOnce(copy.promise);
  await list.restore();
  expect(list.restoreError).toBe("broken");
  expect(list.backupsOpen).toBe(true);
  expect(list.worlds).toEqual([home]);
  const pending = list.restore();
  await list.restore();
  await list.backUp(home);
  expect(api.backUpWorld).not.toHaveBeenCalled();
  expect(api.restoreWorld).toHaveBeenCalledTimes(2);
  expect(api.restoreWorld).toHaveBeenLastCalledWith("one", backup);
  vi.mocked(api.worlds).mockResolvedValueOnce([home, { ...home, folder: "Home (2)" }]);
  copy.resolve("Home (2)");
  await pending;
  expect(list.backupsOpen).toBe(false);
  expect(list.notice).toBe("Home (2)");
  expect(list.worlds?.map(worldTitle)).toEqual(["Home", "Home · Home (2)"]);
});

test("a running instance allows browsing but refuses writes", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), true);
  await list.load();
  await list.showBackups();
  list.askDelete(home);
  list.askRename(home);
  await list.backUp(home);
  await list.openFolder(home);
  expect(api.openWorldFolder).toHaveBeenCalledWith("one", "Home");
  expect(api.backUpWorld).not.toHaveBeenCalled();
  expect(list.backupsOpen || list.confirming || list.renameOpen).toBe(false);
});

test("a completed copy after leaving the view never refreshes another instance", async () => {
  const first = new WorldListState(new InstanceWorlds("one"), false);
  const stop = first.connect();
  await first.showBackups();
  const copy = Promise.withResolvers<string>();
  vi.mocked(api.restoreWorld).mockReturnValueOnce(copy.promise);
  const pending = first.restore();
  stop();
  const next = new WorldListState(new InstanceWorlds("two"), false);
  await next.showBackups();
  copy.resolve("Home");
  await pending;
  expect(api.worlds).toHaveBeenCalledTimes(1);
  expect(next.backupsOpen).toBe(true);
  expect(next.notice).toBe("");
});

test("each change refers to the selected world, including the loaded revision", async () => {
  const list = new WorldListState(new InstanceWorlds("one"), false);
  await list.load();
  await list.backUp(home);
  expect(api.backUpWorld).toHaveBeenCalledWith("one", home);
  list.askRename(home);
  list.newName = "Castle";
  await list.rename();
  expect(api.renameWorld).toHaveBeenCalledWith("one", home, "Castle");
  list.askDelete(home);
  await list.remove(home);
  expect(api.deleteWorld).toHaveBeenCalledWith("one", home);
});
