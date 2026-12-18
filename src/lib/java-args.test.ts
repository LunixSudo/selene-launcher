import { expect, test } from "vitest";
import { hasFlag, toggleFlag } from "./java-args.ts";

test("changing a preset preserves quoted paths and repeated spaces", () => {
  const path = String.raw`-Dconfig="C:\My  Game\user.json"`;
  const args = toggleFlag(path, "g1", true);
  expect(hasFlag(args, "g1")).toBe(true);
  expect(toggleFlag(args, "g1", false)).toBe(path);
  const zgc = toggleFlag(args, "zgc", true);
  expect(zgc).toBe(`${path} -XX:+UseZGC`);
  expect(toggleFlag(zgc, "zgc", true)).toBe(zgc);
});

test("collector names inside quoted properties are not active flags", () => {
  const title = '-Dlabel="With -XX:+UseZGC tests"';
  expect(hasFlag(title, "zgc")).toBe(false);
  expect(toggleFlag(title, "zgc", false)).toBe(title);
});
