import { open } from "@tauri-apps/plugin-dialog";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { local, type ServerArchive } from "#lib/local-servers.ts";
import { goto } from "$app/navigation";
import { chooseServerArchive, importArchives, serverImports } from "./server-imports.svelte.ts";
import { toast } from "./toasts.svelte.ts";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: String }));
vi.mock("#lib/i18n/local-servers.ts", () => ({ serverError: String, serverText: String }));
vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("./toasts.svelte.ts", () => ({ toast: vi.fn() }));
vi.mock("./server-library.svelte.ts", () => ({ serverLibrary: { installing: null } }));

const archive: ServerArchive = {
  path: "C:/worlds/Home.ZIP",
  name: "Home",
  engine: "paper",
  version: "1.21.4",
  size: 222,
  modified: null,
};
const game = "C:/packs/Moon.zip";
const packs = vi.fn(async (_paths: string[]) => {});

beforeEach(() => {
  vi.stubGlobal("document", { querySelector: () => null });
  vi.stubGlobal("location", new URL("https://selene.test/servers"));
  vi.spyOn(local, "inspectArchive").mockImplementation(async (path) =>
    path === archive.path ? archive : null,
  );
});
afterEach(() => {
  serverImports.pending = null;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

test("dragging a server onto a detail page opens a new server form without replacing files", async () => {
  location.search = "?server=old";
  vi.mocked(goto).mockImplementationOnce(async () => {
    location.search = "";
  });
  await importArchives([archive.path], packs);
  expect(goto).toHaveBeenCalledWith("/servers");
  expect(serverImports.pending).toEqual(archive);
  expect(packs).not.toHaveBeenCalled();
  expect(serverImports.checking).toBe(false);
});

test("a mixed drop never starts a partial batch", async () => {
  await importArchives([game, "b.mrpack", archive.path], packs);
  expect(packs).not.toHaveBeenCalled();
  expect(serverImports.pending).toBeNull();
  expect(toast).toHaveBeenCalledWith(expect.objectContaining({ body: "singleArchive" }));
});

test("ordinary ZIP packs and mrpacks still go to the pack importer in order", async () => {
  await importArchives(["a.mrpack", game, "b.MRPACK", game, "no.txt"], packs);
  expect(packs).toHaveBeenCalledWith(["a.mrpack", game, "b.MRPACK"]);
  expect(local.inspectArchive).toHaveBeenCalledExactlyOnceWith(game);
  expect(serverImports.pending).toBeNull();
});

test("the archive picker can be cancelled, rejects modpacks and accepts servers", async () => {
  vi.mocked(open)
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce(game)
    .mockResolvedValueOnce(archive.path);
  await chooseServerArchive();
  expect(local.inspectArchive).not.toHaveBeenCalled();
  await chooseServerArchive();
  expect(toast).toHaveBeenCalledWith(expect.objectContaining({ body: "archiveFormat" }));
  expect(serverImports.pending).toBeNull();
  await chooseServerArchive();
  expect(serverImports.pending).toEqual(archive);
});

test("a cancelled page change never queues an import for a future visit", async () => {
  location.pathname = "/friends";
  await importArchives([archive.path], packs);
  expect(serverImports.pending).toBeNull();
  expect(packs).not.toHaveBeenCalled();
});
