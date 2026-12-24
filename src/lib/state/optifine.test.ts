import { beforeEach, expect, test, vi } from "vitest";
import { api, type OptifineState } from "#lib/api.ts";
import { InstalledContent } from "./installed-content.svelte.ts";
import { Optifine } from "./optifine.svelte.ts";

const listen = vi.hoisted(() =>
  vi.fn<(name: string, handler: (event: { payload: string }) => void) => Promise<() => void>>(),
);
vi.mock("@tauri-apps/api/event", () => ({ listen }));
vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: { optifineState: vi.fn(), openOptifine: vi.fn(), installedContent: vi.fn() },
}));

const listeners = new Map<string, (event: { payload: string }) => void>();
const file = {
  fileName: "example.jar",
  enabled: true,
  sha1: "",
  size: 9,
  title: null,
  iconUrl: null,
  versionNumber: null,
  project: null,
  issues: [],
  fitsVersion: null,
};

beforeEach(() => {
  vi.resetAllMocks();
  listeners.clear();
  listen.mockImplementation(async (name, handler) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  });
  vi.mocked(api.optifineState).mockResolvedValue("available");
  vi.mocked(api.installedContent).mockResolvedValue([file]);
});

test("checking waits for files and ignores a refresh with the same names", async () => {
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const stop = state.connect();
  state.filesChanged(null);
  expect(api.optifineState).not.toHaveBeenCalled();
  state.filesChanged([file]);
  state.filesChanged([{ ...file, title: "Changed" }]);
  await vi.waitFor(() => expect(state.status).toBe("available"));
  expect(api.optifineState).toHaveBeenCalledOnce();
  state.filesChanged([]);
  expect(api.optifineState).toHaveBeenCalledTimes(2);
  stop();
});

test("the first status check waits until both native listeners are ready", async () => {
  const pending = Promise.withResolvers<() => void>();
  const release = vi.fn();
  listen.mockReturnValueOnce(pending.promise);
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const stop = state.connect();
  const checks = [state.check(), state.check()];
  expect(api.optifineState).not.toHaveBeenCalled();
  pending.resolve(release);
  await Promise.all(checks);
  expect(listen).toHaveBeenCalledTimes(2);
  expect(api.optifineState).toHaveBeenCalledOnce();
  stop();
  expect(release).toHaveBeenCalledOnce();
});

test("reconnecting the same list ignores a delayed subscription from the old view", async () => {
  const pending = Promise.withResolvers<() => void>();
  const release = vi.fn();
  listen.mockReturnValueOnce(pending.promise);
  const list = new InstalledContent("a", "mod", null);
  const state = new Optifine(list);
  const stop = state.connect();
  state.filesChanged([file]);
  stop();
  const disconnect = state.connect();
  pending.resolve(release);
  await state.check();
  expect(release).toHaveBeenCalledOnce();
  expect(listeners.size).toBe(2);
  expect(state.status).toBe("available");
  listeners.get("optifine-installed")?.({ payload: "a" });
  expect(api.installedContent).toHaveBeenCalledOnce();
  disconnect();
  expect(listeners.size).toBe(0);
});

test("a late open failure cannot undo an installation event in the same instance", async () => {
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const stop = state.connect();
  await state.check();
  const pending = Promise.withResolvers<void>();
  vi.mocked(api.openOptifine).mockReturnValueOnce(pending.promise);
  const opening = state.open();
  listeners.get("optifine-installed")?.({ payload: "a" });
  pending.reject("late");
  await opening;
  expect(state.status).toBe("installed");
  expect(state.error).toBe("");
  stop();
});

test("only an installation in this instance supersedes an unfinished check", async () => {
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const stop = state.connect();
  const slow = Promise.withResolvers<OptifineState>();
  vi.mocked(api.optifineState).mockReturnValueOnce(slow.promise);
  const pending = state.check();
  await vi.waitFor(() => expect(listeners.size).toBe(2));
  listeners.get("optifine-installed")?.({ payload: "b" });
  expect(api.installedContent).not.toHaveBeenCalled();
  listeners.get("optifine-installed")?.({ payload: "a" });
  slow.reject("offline");
  await pending;
  expect(api.installedContent).toHaveBeenCalledOnce();
  expect(state.status).toBe("installed");
  expect(state.error).toBe("");
  stop();
  expect(listeners.size).toBe(0);
});

test("errors can be retried without opening multiple windows or bypassing the clash warning", async () => {
  const list = new InstalledContent("a", "mod", null);
  list.files = [{ ...file, fileName: "embeddium.jar" }];
  const state = new Optifine(list);
  const stop = state.connect();
  vi.mocked(api.optifineState).mockRejectedValueOnce("offline");
  await state.check();
  expect(state.error).toBe("offline");
  await state.check();
  expect(state.error).toBe("");
  state.requestOpen();
  expect(state.clashing).toBe(true);
  expect(api.openOptifine).not.toHaveBeenCalled();
  await Promise.all([state.open(), state.open()]);
  expect(api.openOptifine).toHaveBeenCalledOnce();
  listeners.get("optifine-failed")?.({ payload: "a" });
  expect(state.downloadFailed).toBe(true);
  await state.open();
  expect(api.openOptifine).toHaveBeenCalledTimes(2);
  expect(state.downloadFailed).toBe(false);
  stop();
});

test("a disabled renderer does not trigger a compatibility warning", async () => {
  const list = new InstalledContent("a", "mod", null);
  list.files = [{ ...file, enabled: false, fileName: "embeddium.jar" }];
  const state = new Optifine(list);
  const stop = state.connect();
  await state.check();
  state.requestOpen();
  expect(state.clashing).toBe(false);
  expect(api.openOptifine).toHaveBeenCalledExactlyOnceWith("a");
  stop();
});

test("a failed subscription is cleaned up and can be retried", async () => {
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const release = vi.fn();
  listen.mockResolvedValueOnce(release).mockRejectedValueOnce("unavailable");
  const stop = state.connect();
  await vi.waitFor(() => expect(state.error).toBe("unavailable"));
  expect(release).toHaveBeenCalledOnce();
  await state.check();
  expect(state.status).toBe("available");
  expect(listeners.size).toBe(2);
  stop();
});

test("a late subscription after closing the list is immediately released", async () => {
  const state = new Optifine(new InstalledContent("a", "mod", null));
  const pending = Promise.withResolvers<() => void>();
  const release = vi.fn();
  listen.mockReturnValueOnce(pending.promise);
  const stop = state.connect();
  stop();
  pending.resolve(release);
  await vi.waitFor(() => expect(release).toHaveBeenCalledOnce());
  expect(listen).toHaveBeenCalledOnce();
});
