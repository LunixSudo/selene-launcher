import { beforeEach, expect, test, vi } from "vitest";
import { api, type LauncherUpdate } from "#lib/api.ts";
import { finishServerEdits } from "./server-editor.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: { checkUpdate: vi.fn(), installUpdate: vi.fn() },
}));
vi.mock("#lib/errors.ts", () => ({ describeError: () => "offline" }));
vi.mock("./server-editor.svelte.ts", () => ({ finishServerEdits: vi.fn() }));
vi.mock("./launcher-settings.svelte.ts", () => ({
  launcherSettings: { finishSave: vi.fn().mockResolvedValue("") },
}));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));

const update = { version: "2.0.0", notes: "Better downloads", portable: false };

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
});

test("a failed check never reports that the launcher is up to date", async () => {
  const { launcherUpdate, checkForUpdate } = await import("./update.svelte.ts");
  vi.mocked(api.checkUpdate).mockRejectedValueOnce(new Error("network"));
  await checkForUpdate();
  expect(launcherUpdate.error).toBe("offline");
  expect(launcherUpdate.checked).toBe(false);
  expect(launcherUpdate.checking).toBe(false);
  vi.mocked(api.checkUpdate).mockResolvedValueOnce(null);
  await checkForUpdate();
  expect(launcherUpdate.error).toBeNull();
  expect(launcherUpdate.checked).toBe(true);
});

test("startup and a manual click share one request", async () => {
  const { launcherUpdate, checkForUpdate } = await import("./update.svelte.ts");
  const latest = Promise.withResolvers<LauncherUpdate | null>();
  vi.mocked(api.checkUpdate).mockReturnValueOnce(latest.promise);
  const a = checkForUpdate();
  const b = checkForUpdate();
  latest.resolve(update);
  await Promise.all([a, b]);
  expect(api.checkUpdate).toHaveBeenCalledTimes(1);
  expect(launcherUpdate.available).toEqual(update);
});

test("only the shown version is requested and a changed offer replaces it", async () => {
  const { launcherUpdate, installUpdate, checkForUpdate } = await import("./update.svelte.ts");
  await installUpdate();
  expect(api.installUpdate).not.toHaveBeenCalled();
  vi.mocked(api.checkUpdate).mockResolvedValueOnce(update);
  await checkForUpdate();
  const installing = Promise.withResolvers<LauncherUpdate | null>();
  launcherUpdate.open = true;
  vi.mocked(api.installUpdate).mockReturnValueOnce(installing.promise);
  const first = installUpdate();
  const second = installUpdate();
  expect(launcherUpdate.installing).toBe(true);
  await checkForUpdate();
  expect(api.checkUpdate).toHaveBeenCalledTimes(1);
  const newer = { ...update, version: "2.0.1" };
  installing.resolve(newer);
  await Promise.all([first, second]);
  expect(api.installUpdate).toHaveBeenCalledExactlyOnceWith(update.version);
  expect(launcherUpdate.available).toEqual(newer);
  expect(launcherUpdate.open).toBe(true);
  expect(launcherUpdate.installing).toBe(false);
  vi.mocked(api.installUpdate).mockResolvedValueOnce(null);
  await installUpdate();
  expect(launcherUpdate.available).toBeNull();
  expect(launcherUpdate.open).toBe(false);
});

test("a draft failure blocks installation until the save succeeds", async () => {
  const { launcherUpdate, installUpdate, checkForUpdate } = await import("./update.svelte.ts");
  vi.mocked(api.checkUpdate).mockResolvedValueOnce(update);
  await checkForUpdate();
  launcherUpdate.open = true;
  vi.mocked(finishServerEdits).mockRejectedValueOnce(new Error("quota"));
  vi.mocked(api.installUpdate).mockResolvedValueOnce(null);
  await installUpdate();
  expect(api.installUpdate).not.toHaveBeenCalled();
  expect(launcherUpdate.error).toBe("workbench.draftError");
  expect(launcherUpdate.open).toBe(true);
  await installUpdate();
  expect(api.installUpdate).toHaveBeenCalledExactlyOnceWith(update.version);
  expect(launcherUpdate.error).toBeNull();
});

test("opening the portable release page leaves the editor running", async () => {
  const { installUpdate, checkForUpdate } = await import("./update.svelte.ts");
  const portable = { ...update, portable: true };
  vi.mocked(api.checkUpdate).mockResolvedValueOnce(portable);
  vi.mocked(api.installUpdate).mockResolvedValueOnce(portable);
  await checkForUpdate();
  await installUpdate();
  expect(api.installUpdate).toHaveBeenCalledExactlyOnceWith(update.version);
  expect(finishServerEdits).not.toHaveBeenCalled();
});

test("failed downloads keep the offer and can be retried", async () => {
  const { launcherUpdate, installUpdate, checkForUpdate } = await import("./update.svelte.ts");
  vi.mocked(api.checkUpdate).mockResolvedValueOnce(update);
  await checkForUpdate();
  vi.mocked(api.installUpdate).mockRejectedValueOnce(new Error("offline"));
  await installUpdate();
  expect(launcherUpdate.available).toEqual(update);
  expect(launcherUpdate.error).toBe("offline");
  expect(launcherUpdate.installing).toBe(false);
  vi.mocked(api.installUpdate).mockResolvedValueOnce(null);
  await installUpdate();
  expect(launcherUpdate.error).toBeNull();
  expect(api.installUpdate).toHaveBeenCalledTimes(2);
});
