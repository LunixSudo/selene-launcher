import { expect, test } from "vitest";
import { COVERS, coverOf, iconOf, sceneOf } from "./appearance.ts";

test("a missing or obsolete cover resolves to the same scene for a given instance", () => {
  const expected = coverOf("home", null);
  expect(typeof expected).toBe("string");
  for (const name of ["", "removed", "constructor", "toString"]) {
    expect(coverOf("home", name)).toBe(expected);
    expect(sceneOf("home", name)).toEqual(sceneOf("home", null));
  }
  expect(iconOf("constructor")).toBe(iconOf(null));
});

test("the shortcut and tile use the same scene crop", () => {
  expect(coverOf("home", "plains")).toContain("30% 60%");
  expect(sceneOf("home", "plains")?.src).toBe("/covers/plains.png");
  expect(coverOf("home", "aurora")).toBe(COVERS.aurora);
  expect(sceneOf("home", "aurora")).toBeNull();
});
