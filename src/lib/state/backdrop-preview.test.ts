import { afterEach, expect, test } from "vitest";
import { SHADER_BACKDROPS } from "#lib/backdrops.ts";
import { backdropPreview } from "./backdrop-preview.svelte.ts";
import {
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
