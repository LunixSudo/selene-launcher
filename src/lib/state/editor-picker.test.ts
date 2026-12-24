import { invoke } from "@tauri-apps/api/core";
import { expect, test, vi } from "vitest";
import { FilePicker, fileChoices, matchChoices } from "./editor-picker.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("#lib/i18n/local-servers.ts", () => ({ serverError: String }));

test("quick open distinguishes identical names and ranks the actual filename first", () => {
  const paths = [
    "plugins/Editor/config.yml",
    "plugins/Spawn/config.yml",
    "plugins/Spawn/config.yml",
    "src/Spawn.java",
    "config.yml",
  ];
  const entries = fileChoices(paths);
  expect(entries).toHaveLength(4);
  expect(matchChoices(entries, "config.yml")).toHaveLength(3);
  expect(matchChoices(entries, "spawn")[0]?.value).toBe("src/Spawn.java");
  expect(matchChoices(entries, "Spawn\\config").map((c) => c.value)).toEqual([paths[1]]);
  expect(matchChoices(entries, "Spn cf")[0]?.detail).toBe("plugins/Spawn");
  expect(matchChoices(entries, "unknown")).toEqual([]);
});

test("bounded results still include exact hits from the end of a large index", () => {
  const entries = fileChoices([
    ...Array.from({ length: 500 }, (_, i) => `settings${i}.json`),
    "settings.json",
  ]);
  expect(matchChoices(entries, "settings")).toHaveLength(60);
  expect(matchChoices(entries, "settings")[0]?.value).toBe("settings0.json");
  expect(matchChoices(entries, "settings.json")[0]?.value).toBe("settings.json");
});

test("quick open loads names on demand and a closed search cannot replace newer results", async () => {
  const pending = Promise.withResolvers<unknown>();
  const picker = new FilePicker("one", () => ["draft.ts"]);
  expect(invoke).not.toHaveBeenCalled();
  vi.mocked(invoke)
    .mockReturnValueOnce(pending.promise)
    .mockRejectedValueOnce("busy")
    .mockResolvedValueOnce({ paths: ["config.yml"], truncated: true });
  const first = picker.open();
  expect(picker.choices[0]?.value).toBe("draft.ts");
  picker.close();
  await picker.open();
  expect(picker.error).toBe("busy");
  await picker.open();
  pending.resolve({ paths: ["stale.js"], truncated: false });
  await first;
  expect(picker.error).toBe("");
  expect(picker.limited).toBe(true);
  expect(picker.choices.map((item) => item.value)).toEqual(["draft.ts", "config.yml"]);
});
