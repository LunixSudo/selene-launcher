import { expect, test } from "vitest";
import { packProperties, readResourcePack, supportsRequiredPack } from "./server-properties.ts";

test("recognizes versions with required resource packs", () => {
  for (const version of ["", "1", "1.16.5", "snapshot", "26beta.1"]) {
    expect(supportsRequiredPack(version)).toBe(false);
  }
  for (const version of ["1.17", "1.21.4", "26.1"]) {
    expect(supportsRequiredPack(version)).toBe(true);
  }
});

test("changing a pack preserves hand-written properties and only replaces the generated block", () => {
  const input =
    "# notes\r\nresource-pack: https\\://old.example/\\\r\n pack.zip\r\nmotd=Server\r\n";
  expect(readResourcePack(input).url).toBe("https://old.example/pack.zip");
  const pack = { url: "https://example.org/a new.zip", sha1: "A".repeat(40), required: true };
  const first = packProperties(input, pack);
  expect(first.startsWith(input)).toBe(true);
  expect(readResourcePack(first)).toEqual({
    ...pack,
    url: "https://example.org/a%20new.zip",
    sha1: "a".repeat(40),
  });
  const next = packProperties(first, { ...pack, url: "" });
  expect(next.split("# Selene resource pack")).toHaveLength(2);
  expect(readResourcePack(next)).toEqual({ url: "", sha1: "", required: false });
});
