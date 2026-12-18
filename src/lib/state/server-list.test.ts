import { beforeEach, expect, test, vi } from "vitest";
import { api, type Server } from "#lib/api.ts";
import { ServerListState } from "./server-list.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: (error: Error) => error.message }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/api.ts", () => ({
  api: { servers: vi.fn(), saveServers: vi.fn() },
  isCommandError: (error: Error) => "kind" in error,
}));

const first: Server = { name: "Survival", address: "play.example.com", icon: "png" };
const second: Server = { name: "Build", address: "build.example.com", icon: null };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.servers).mockResolvedValue([first, second]);
});

test("loading and failed reads never permit replacing the list with a single entry", async () => {
  const list = new ServerListState("one", false);
  const read = Promise.withResolvers<Server[]>();
  vi.mocked(api.servers).mockReturnValueOnce(read.promise);
  const loading = list.load();
  list.show("add");
  expect(list.open).toBe(false);
  read.reject(new Error("locked"));
  await loading;
  expect(list.servers).toBeNull();
  expect(list.error).toBe("locked");
  list.show("add");
  list.address = "new.example.com";
  await list.submit();
  expect(api.saveServers).not.toHaveBeenCalled();

  await list.load();
  expect(list.error).toBe("");
  list.show("add");
  list.address = "   ";
  await list.submit();
  expect(api.saveServers).not.toHaveBeenCalled();
  list.address = " new.example.com ";
  await list.submit();
  expect(api.saveServers).toHaveBeenCalledWith(
    "one",
    [first, second, { name: "servers.namePlaceholder", address: "new.example.com", icon: null }],
    [first, second],
  );
});

test("stale responses and dialogs cannot change another instance or a later list", async () => {
  const list = new ServerListState("one", false);
  const read = Promise.withResolvers<Server[]>();
  vi.mocked(api.servers).mockReturnValueOnce(read.promise);
  const disconnect = list.connect();
  await list.load();
  read.resolve([]);
  await read.promise;
  expect(list.servers).toEqual([first, second]);
  list.show("remove", { ...first });
  expect(list.open).toBe(false);
  list.show("remove", first);
  disconnect();
  await list.submit();
  const running = new ServerListState("two", true);
  await running.load();
  running.show("add");
  running.show("edit", first);
  running.show("remove", second);
  expect(running.open).toBe(false);
  await running.submit();
  expect(api.saveServers).not.toHaveBeenCalled();
});

test("failed saves retain the draft and a retry is submitted only once", async () => {
  const list = new ServerListState("one", false);
  await list.load();
  const write = Promise.withResolvers<void>();
  vi.mocked(api.saveServers)
    .mockRejectedValueOnce(new Error("locked"))
    .mockReturnValueOnce(write.promise);
  list.show("edit", first);
  list.name = " Renamed ";
  await list.submit();
  expect(list.open).toBe(true);
  expect(list.name).toBe(" Renamed ");
  expect(list.address).toBe(first.address);
  expect(list.error).toBe("locked");
  expect(list.servers).toEqual([first, second]);
  const retry = list.submit();
  await list.submit();
  list.show("remove", second);
  expect(api.saveServers).toHaveBeenCalledTimes(2);
  const expected = [{ ...first, name: "Renamed" }, second];
  expect(api.saveServers).toHaveBeenLastCalledWith("one", expected, [first, second]);
  write.resolve();
  await retry;
  expect(list.open).toBe(false);
  expect(list.error).toBe("");
  expect(list.servers).toEqual(expected);
});

test.each(["serverListChanged", "invalidServerList"])(
  "%s blocks stale writes until the user reloads the new order",
  async (kind) => {
    const list = new ServerListState("one", false);
    await list.load();
    list.show("remove", first);
    expect(api.saveServers).not.toHaveBeenCalled();
    vi.mocked(api.saveServers).mockRejectedValueOnce({ kind, message: "stale" });
    await list.submit();
    expect(list.open).toBe(true);
    expect(list.changed).toBe(true);
    expect(list.error).toBe("stale");
    expect(list.servers).toEqual([first, second]);
    await list.submit();
    list.open = false;
    list.show("add");
    expect(list.open).toBe(false);
    expect(api.saveServers).toHaveBeenCalledTimes(1);

    vi.mocked(api.servers).mockResolvedValueOnce([second, first]);
    await list.load();
    expect(list.changed).toBe(false);
    list.show("remove", first);
    await list.submit();
    expect(api.saveServers).toHaveBeenLastCalledWith("one", [second], [second, first]);
    expect(list.servers).toEqual([second]);
  },
);

test("a successfully loaded empty list can be populated and changed addresses lose old icons", async () => {
  const list = new ServerListState("one", false);
  vi.mocked(api.servers).mockResolvedValueOnce([]);
  await list.load();
  list.show("add");
  list.name = second.name;
  list.address = second.address;
  await list.submit();
  expect(api.saveServers).toHaveBeenCalledWith("one", [second], []);

  await list.load();
  list.show("edit", first);
  list.address = "other.example.com";
  await list.submit();
  expect(list.servers?.[0]).toEqual({ ...first, address: "other.example.com", icon: null });
});

test("editing one of two identical entries keeps the other row in place", async () => {
  const duplicate = { ...first };
  vi.mocked(api.servers).mockResolvedValueOnce([first, duplicate, second]);
  const list = new ServerListState("one", false);
  await list.load();
  list.show("edit", duplicate);
  list.name = "Renamed";
  await list.submit();
  expect(api.saveServers).toHaveBeenCalledWith(
    "one",
    [first, { ...duplicate, name: "Renamed" }, second],
    [first, duplicate, second],
  );
});
