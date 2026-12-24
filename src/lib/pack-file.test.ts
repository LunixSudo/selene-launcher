import { expect, test } from "vitest";
import { packSaveOptions } from "./pack-file.ts";

test("the archive suffix follows the chosen format", () => {
  expect(packSaveOptions("Зима 1.21 🏔️", "mrpack")).toEqual({
    defaultPath: "Зима 1.21 🏔️.mrpack",
    filters: [{ name: "Modrinth", extensions: ["mrpack"] }],
  });
  expect(packSaveOptions("Lite", "curseforge")).toEqual({
    defaultPath: "Lite.zip",
    filters: [{ name: "CurseForge", extensions: ["zip"] }],
  });
});

test("an imported name cannot suggest a path or a device", () => {
  const name = (title: string) => packSaveOptions(title, "mrpack").defaultPath;
  expect(name(' ..\\ Ночь : утро? /* "конец" <>\n .')).toBe("Ночь утро конец.mrpack");
  expect(name("\0... \n")).toBe("Selene.mrpack");
  for (const reserved of ["nul", "PRN.yml", "COM1", "LPT³.2", "conin$", "AUX .test"]) {
    expect(name(reserved)).toBe("Selene.mrpack");
  }
  expect(name("auxiliary")).toBe("auxiliary.mrpack");
  for (const glyph of ["✨", "🚀"]) {
    expect(name(glyph.repeat(220))).toBe(`${glyph.repeat(100)}.mrpack`);
  }
});
