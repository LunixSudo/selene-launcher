import { assert, beforeEach, expect, test, vi } from "vitest";
import { readServerText, writeServerText } from "#lib/server-files.ts";
import { readResourcePack } from "#lib/server-properties.ts";
import { ServerResourcePack } from "./server-resource-pack.svelte.ts";

vi.mock("#lib/i18n/local-servers.ts", () => ({ serverError: String }));
vi.mock("#lib/server-files.ts", () => ({
  readServerText: vi.fn(),
  writeServerText: vi.fn(),
}));

const original = [
  "resource-pack=https://example.org/old.zip",
  "resource-pack-sha1=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "require-resource-pack=true",
].join("\n");

let pack: ServerResourcePack;

beforeEach(async () => {
  vi.resetAllMocks();
  vi.mocked(readServerText).mockResolvedValue(original);
  pack = new ServerResourcePack(() => ({ id: "A", version: "1.21", running: false }));
  await pack.read();
});

test("clearing a resource pack does not carry its hash or requirement into the next pack", async () => {
  pack.url = "";
  await pack.save();
  expect(pack.saved).toBe(true);
  expect(pack.sha1).toBe("");
  expect(pack.required).toBe(false);
  pack.url = "https://example.org/new.zip";
  await pack.save();
  expect(writeServerText).toHaveBeenCalledTimes(2);
  const saved = vi.mocked(writeServerText).mock.lastCall?.[3];
  assert.isDefined(saved);
  expect(readResourcePack(saved)).toEqual({ url: pack.url, sha1: "", required: false });
});

test("a failed save keeps the draft and the original file for a retry", async () => {
  vi.mocked(writeServerText).mockRejectedValueOnce("conflict");
  pack.url = "https://example.org/edited.zip";
  await pack.save();
  expect(pack.error).toBe("conflict");
  expect(pack.saved).toBe(false);
  expect(pack.url).toBe("https://example.org/edited.zip");
  await pack.save();
  expect(writeServerText).toHaveBeenLastCalledWith(
    "A",
    "server.properties",
    original,
    expect.any(String),
  );
  expect(pack.saved).toBe(true);
  expect(pack.error).toBe("");
});
