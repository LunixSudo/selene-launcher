import { readFileSync } from "node:fs";
import { afterEach, expect, test } from "vitest";
import { previewImage, SHADER_BACKDROPS } from "#lib/backdrops.ts";
import { backdropPreview } from "./backdrop-preview.svelte.ts";
import {
  ACCENTS,
  BACKDROPS,
  BEAUTIFUL,
  FAST,
  INSTANCE_BACKDROPS,
  replaceSettings,
  settings,
} from "./settings.svelte.ts";

afterEach(() => {
  backdropPreview.close();
  replaceSettings({});
});

test("the gallery has local previews for every theme and accent without WebGL", () => {
  const paths = new Set<string>();
  for (const kind of SHADER_BACKDROPS) {
    for (const theme of ["light", "dark"]) {
      for (const accent of Object.keys(ACCENTS)) {
        paths.add(previewImage(kind, accent, theme));
      }
    }
  }
  for (const path of paths) {
    const bytes = readFileSync(`static${path}`);
    expect(bytes.toString("ascii", 8, 12), path).toBe("WEBP");
  }
  expect(previewImage("stars", "pink", "light")).toBe(previewImage("stars", "blue", "light"));
  expect(previewImage("halo", "green", "dark")).not.toBe(previewImage("halo", "blue", "dark"));
  expect(previewImage("rays", "blue", "dark")).not.toBe(previewImage("rays", "blue", "light"));
});

test("previewing from a plain background leaves the saved look untouched on cancel", () => {
  replaceSettings(FAST);
  backdropPreview.open();
  expect(backdropPreview.kind).toBe("aurora");
  backdropPreview.step(1);
  expect(settings.backdrop).toBe("none");
  backdropPreview.close();
  expect(backdropPreview.kind).toBeNull();
  expect(settings.backdrop).toBe("none");
  expect(settings.motion).toBe(false);
});

test("the closing preview keeps its caption and reopens on the saved background", () => {
  replaceSettings(BEAUTIFUL);
  backdropPreview.open();
  backdropPreview.step(1);
  const caption = backdropPreview.kind;
  backdropPreview.close();
  backdropPreview.step(1);
  expect(backdropPreview.active).toBe(false);
  expect(backdropPreview.kind).toBeNull();
  expect(backdropPreview.selected).toBe(caption);
  backdropPreview.open();
  expect(backdropPreview.kind).toBe(settings.backdrop);
  expect(backdropPreview.kind).not.toBe(caption);
});

test("the carousel wraps in both directions and saves only the chosen background", () => {
  replaceSettings(BEAUTIFUL);
  expect(settings.motion).toBe(true);
  backdropPreview.open();
  expect(backdropPreview.kind).toBe(settings.backdrop);
  const seen = new Set();
  for (const _ of SHADER_BACKDROPS) {
    seen.add(backdropPreview.kind);
    backdropPreview.step(1);
  }
  expect(seen).toEqual(new Set(SHADER_BACKDROPS));
  expect(backdropPreview.kind).toBe(settings.backdrop);
  backdropPreview.step(-1);
  const selected = backdropPreview.kind;
  expect(selected).not.toBe(settings.backdrop);
  backdropPreview.close(true);
  expect(settings.backdrop).toBe(selected);
  expect(settings.motion).toBe(true);
  expect(backdropPreview.kind).toBeNull();
});

test("all scenes survive settings import for the launcher, instances and saved looks", () => {
  for (const backdrop of SHADER_BACKDROPS) {
    expect(BACKDROPS).toContain(backdrop);
    expect(INSTANCE_BACKDROPS).toContain(backdrop);
    replaceSettings({
      backdrop,
      instanceBackdrops: { example: backdrop },
      presets: [{ name: "Evening", look: { backdrop } }],
    });
    expect(settings.backdrop).toBe(backdrop);
    expect(settings.instanceBackdrops.example).toBe(backdrop);
    expect(settings.presets[0]?.look.backdrop).toBe(backdrop);
  }
});
