import { afterEach, expect, test } from "vitest";
import { readDesigns } from "#lib/backdrops/designs.ts";
import { backdropPreview as preview } from "./backdrop-preview.svelte.ts";
import { BEAUTIFUL, currentLook, replaceSettings, settings } from "./settings.svelte.ts";

const design = {
  id: "custom-1",
  name: "Polar light",
  shader: "tide",
  hue: 90,
  speed: 125,
  mirror: true,
} as const;

afterEach(() => {
  preview.close();
  replaceSettings({});
});

test("cancel discards every change and a blank name cannot create a gallery entry", () => {
  replaceSettings(BEAUTIFUL);
  preview.open("new");
  expect(preview.kind).toBe("aurora");
  preview.step(-1);
  expect(preview.kind).toBe("waves");
  Object.assign(preview.draft ?? {}, { name: "  ", speed: 180, hue: -118 });
  preview.close(true);
  expect(preview.active).toBe(true);
  expect(settings.customBackdrops).toEqual([]);
  preview.close();
  expect(settings.backdrop).toBe("aurora");
  expect(settings.motion).toBe(true);
  preview.open();
  expect(preview.draft).toBeNull();
  expect(preview.kind).toBe("aurora");
});

test("creating and editing a design preserves its identity for instances and styles", () => {
  replaceSettings({ backdrop: "tide" });
  preview.open("new");
  Object.assign(preview.draft ?? {}, { name: " Polar light ", speed: 125, hue: 90, mirror: true });
  preview.close(true);
  expect(settings.customBackdrops).toEqual([design]);
  expect(settings.backdrop).toBe(design.id);
  settings.instanceBackdrops.home = design.id;
  settings.presets = [{ name: "Evening", look: currentLook() }];
  preview.open("edit");
  expect(preview.editing).toBe(true);
  preview.step(1);
  expect(preview.kind).toBe("dunes");
  expect(settings.customBackdrops[0]?.shader).toBe("tide");
  preview.close();
  expect(settings.customBackdrops).toEqual([design]);
  preview.open("edit");
  Object.assign(preview.draft ?? {}, { name: "Evening moon" });
  preview.close(true);

  replaceSettings(JSON.parse(JSON.stringify(settings)));
  expect(settings.backdrop).toBe(design.id);
  expect(settings.instanceBackdrops.home).toBe(design.id);
  expect(settings.presets[0]?.look.backdrop).toBe(design.id);
  expect(settings.customBackdrops).toEqual([{ ...design, name: "Evening moon" }]);
  expect(settings.motion).toBe(false);
  preview.open();
  preview.step(1);
  expect(preview.kind).toBe("aurora");
  preview.step(-1);
  expect(preview.kind).toBe(design.id);
});

test("a variation starts with a copy and gets a free ID after an import", () => {
  const other = { ...design, id: "custom-3" };
  replaceSettings({ backdrop: design.id, customBackdrops: [design, other] });
  preview.open("new");
  expect(preview.draft).toEqual({ ...design, id: "custom-4", name: "" });
  expect(preview.editing).toBe(false);
  Object.assign(preview.draft ?? {}, { name: "Copy" });
  preview.close(true);
  expect(settings.customBackdrops).toHaveLength(3);
  expect(settings.backdrop).toBe("custom-4");
});

test("only confirmed deletion replaces references with the last saved base scene", () => {
  const other = { ...design, id: "custom-2" };
  replaceSettings({
    backdrop: design.id,
    customBackdrops: [design, other],
    instanceBackdrops: { home: design.id, creative: other.id, survival: "cover" },
    presets: [{ name: "Evening", look: { backdrop: design.id } }],
  });
  preview.open("edit");
  preview.remove();
  expect(settings.customBackdrops).toHaveLength(2);
  preview.step(1);
  preview.confirming = true;
  preview.remove();
  expect(preview.active).toBe(false);
  expect(settings.backdrop).toBe(design.shader);
  expect(settings.customBackdrops).toEqual([other]);
  expect(settings.instanceBackdrops).toEqual({
    home: design.shader,
    creative: other.id,
    survival: "cover",
  });
  expect(settings.presets[0]?.look.backdrop).toBe(design.shader);
});

test("the importer accepts only known shaders and bounded numeric parameters", () => {
  expect(readDesigns("invalid")).toEqual([]);
  expect(readDesigns([null, 1, [], false, {}])).toEqual([]);
  const invalid = [
    { shader: "cover" },
    { shader: "custom-1" },
    { shader: "constructor" },
    { shader: ["aurora"] },
    { shader: "https://example.invalid/scene" },
    { shader: "void main() {}" },
    { name: " " },
    { name: "a".repeat(33) },
    { id: "../other" },
    { id: "custom-1/extra" },
    { id: "custom-0" },
    { speed: 0 },
    { speed: 300 },
    { speed: "25" },
    { hue: -181 },
    { hue: Number.NaN },
    { hue: "0deg) blur(4px" },
    { mirror: "yes" },
  ].map((bad) => ({ ...design, ...bad }));
  replaceSettings({
    backdrop: design.id,
    customBackdrops: invalid,
    instanceBackdrops: { home: design.id, other: "stars" },
    presets: [{ name: "Evening", look: { backdrop: design.id } }],
  });
  expect(settings.customBackdrops).toEqual([]);
  expect(settings.backdrop).toBe("none");
  expect(settings.instanceBackdrops).toEqual({ other: "stars" });
  expect(settings.presets[0]?.look.backdrop).toBe("none");
  expect(
    readDesigns([
      { ...design, src: "url(...)" },
      { ...design, name: "duplicate" },
    ]),
  ).toEqual([design]);
});
