import { beforeEach, expect, test, vi } from "vitest";
import { api } from "#lib/api.ts";
import { watchFolder } from "./content-watch.ts";

const listen = vi.hoisted(() =>
  vi.fn<(name: string, handler: () => void) => Promise<() => void>>(),
);
vi.mock("@tauri-apps/api/event", () => ({ listen }));
vi.mock("#lib/api.ts", () => ({
  api: { watchContent: vi.fn(), unwatchContent: vi.fn() },
}));

const events = () => ({ ready: vi.fn(), failed: vi.fn(), changed: vi.fn() });
const handlers = new Map<string, () => void>();

beforeEach(() => {
  vi.resetAllMocks();
  handlers.clear();
  listen.mockImplementation(async (name, handler) => {
    handlers.set(name, handler);
    return () => handlers.delete(name);
  });
});

test("a slow start and stop both finish before the newest folder connects", async () => {
  const started = Promise.withResolvers<void>();
  const stopped = Promise.withResolvers<void>();
  vi.mocked(api.watchContent).mockReturnValueOnce(started.promise);
  vi.mocked(api.unwatchContent).mockReturnValueOnce(stopped.promise);
  const old = events();
  const close = watchFolder("a", "dataPack", "one", old);
  await vi.waitFor(() => expect(api.watchContent).toHaveBeenCalledTimes(1));
  close();
  const skip = watchFolder("b", "mod", null, events());
  skip();
  const next = events();
  const finish = watchFolder("a", "dataPack", "two", next);
  handlers.get("content-changed")?.();
  handlers.get("content-watch-error")?.();
  started.resolve();
  await vi.waitFor(() => expect(api.unwatchContent).toHaveBeenCalledTimes(1));
  expect(api.watchContent).toHaveBeenCalledTimes(1);
  stopped.resolve();
  await vi.waitFor(() => expect(next.ready).toHaveBeenCalledOnce());
  expect(old.ready).not.toHaveBeenCalled();
  expect(old.failed).not.toHaveBeenCalled();
  expect(old.changed).not.toHaveBeenCalled();
  expect(api.watchContent).toHaveBeenCalledTimes(2);
  expect(api.watchContent).toHaveBeenLastCalledWith("a", "dataPack", "two");
  handlers.get("content-changed")?.();
  handlers.get("content-watch-error")?.();
  expect(next.changed).toHaveBeenCalledOnce();
  expect(next.failed).toHaveBeenCalledOnce();
  finish();
  await vi.waitFor(() => expect(handlers.size).toBe(0));
});

test("a failed start still loads the list, releases listeners and allows retry", async () => {
  vi.mocked(api.watchContent).mockRejectedValueOnce("locked");
  const failed = events();
  const close = watchFolder("a", "mod", null, failed);
  await vi.waitFor(() => expect(failed.failed).toHaveBeenCalledOnce());
  expect(failed.ready).toHaveBeenCalledOnce();
  expect(handlers.size).toBe(0);
  close();
  const retry = events();
  const finish = watchFolder("a", "mod", null, retry);
  await vi.waitFor(() => expect(retry.ready).toHaveBeenCalledOnce());
  expect(retry.failed).not.toHaveBeenCalled();
  expect(handlers.size).toBe(2);
  finish();
  await vi.waitFor(() => expect(handlers.size).toBe(0));
});

test("closing the tab while subscribing releases the late listener without starting a watch", async () => {
  const pending = Promise.withResolvers<() => void>();
  const remove = vi.fn();
  listen.mockReturnValueOnce(pending.promise);
  const tab = events();
  const close = watchFolder("a", "mod", null, tab);
  await vi.waitFor(() => expect(listen).toHaveBeenCalledOnce());
  close();
  pending.resolve(remove);
  await vi.waitFor(() => expect(remove).toHaveBeenCalledOnce());
  expect(tab.ready).not.toHaveBeenCalled();
  expect(api.watchContent).not.toHaveBeenCalled();
});
