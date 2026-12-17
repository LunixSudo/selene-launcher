import { open, save } from "@tauri-apps/plugin-dialog";
import { beforeEach, expect, test, vi } from "vitest";
import { api, type LauncherConfig } from "#lib/api.ts";
import { LauncherSettings } from "./launcher-settings.svelte.ts";
import { replaceSettings } from "./settings.svelte.ts";

vi.mock("@tauri-apps/api/app", () => ({ getVersion: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("./settings.svelte.ts", () => ({ settings: {}, replaceSettings: vi.fn() }));
vi.mock("#lib/api.ts", () => ({
  api: { config: vi.fn(), setConfig: vi.fn(), importSettings: vi.fn(), exportSettings: vi.fn() },
}));

const existing: LauncherConfig = {
  autoUpdateJava: true,
  autoUpdateMods: false,
  highPerformanceGpu: true,
  maxDownloads: null,
  speedLimitKib: null,
  gameLanguage: null,
  gameWindow: { mode: "standard" },
};

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.config).mockResolvedValue(existing);
});

test("configuration read failure does not fabricate default values", async () => {
  const page = new LauncherSettings();
  vi.mocked(api.config).mockRejectedValueOnce("unavailable");
  await page.load();
  expect(page.loadError).toBe("unavailable");
  expect(page.config).toBeNull();
  page.save({ maxDownloads: 2 });
  expect(api.setConfig).not.toHaveBeenCalled();
  await page.load();
  expect(page.loadError).toBe("");
  expect(page.config).toEqual(existing);
});

test("returning to settings keeps the saved values without a second read", async () => {
  const page = new LauncherSettings();
  await page.load();
  await page.save({ maxDownloads: 4 });
  await page.load();
  expect(api.config).toHaveBeenCalledTimes(1);
  expect(page.config?.maxDownloads).toBe(4);
});

test("edits made during a save are combined in the correct order", async () => {
  const page = new LauncherSettings();
  await page.load();
  const first = Promise.withResolvers<void>();
  vi.mocked(api.setConfig).mockReturnValueOnce(first.promise);
  const saved = page.save({ autoUpdateMods: true });
  page.save({ maxDownloads: 2 });
  page.save({ maxDownloads: 8 });
  expect(api.setConfig).toHaveBeenCalledTimes(1);
  first.reject("previous");
  await saved;
  expect(api.setConfig).toHaveBeenCalledTimes(2);
  expect(api.setConfig).toHaveBeenLastCalledWith({
    ...existing,
    maxDownloads: 8,
    autoUpdateMods: true,
  });
  expect(page.saveError).toBe("");
  expect(page.saving).toBe(false);
});

test("a failed last write returns to the last acknowledged configuration and can be retried", async () => {
  const page = new LauncherSettings();
  await page.load();
  const first = Promise.withResolvers<void>();
  vi.mocked(api.setConfig).mockReturnValueOnce(first.promise).mockRejectedValueOnce("write failed");
  const saved = page.save({ maxDownloads: 4 });
  page.save({ autoUpdateJava: false });
  first.resolve();
  await saved;
  expect(page.config).toEqual({ ...existing, maxDownloads: 4 });
  expect(page.saveError).toBe("write failed");
  await page.retrySave();
  expect(page.config).toEqual({ ...existing, maxDownloads: 4, autoUpdateJava: false });
  expect(page.saveError).toBe("");
});

test("import waits for edits to settle and cannot bring an old failed draft back", async () => {
  const page = new LauncherSettings();
  await page.load();
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.setConfig).mockReturnValueOnce(pending.promise);
  const edit = page.save({ maxDownloads: 8 });
  await page.transfer("import");
  expect(open).not.toHaveBeenCalled();
  pending.reject("disk");
  await edit;
  vi.mocked(open).mockResolvedValueOnce("config.json");
  const launcher = { ...existing, maxDownloads: 4 };
  vi.mocked(api.importSettings).mockResolvedValueOnce({ interface: { theme: "dark" }, launcher });
  await page.transfer("import");
  await page.retrySave();
  expect(api.setConfig).toHaveBeenCalledTimes(1);
  expect(replaceSettings).toHaveBeenCalledWith({ theme: "dark" });
  expect(page.config).toEqual(launcher);
  expect(page.saveError).toBe("");
});

test("file dialog failure leaves the settings usable", async () => {
  const page = new LauncherSettings();
  await page.load();
  vi.mocked(save).mockRejectedValueOnce("dialog");
  await page.transfer("export");
  expect(page.actionError).toBe("dialog");
  expect(page.transferring).toBe(false);
  await page.save({ maxDownloads: 2 });
  expect(api.setConfig).toHaveBeenCalledTimes(1);
});
