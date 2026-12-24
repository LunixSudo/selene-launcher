import { expect, test } from "vitest";
import { ACCENTS } from "./settings.svelte.ts";

function contrastOnWhite(hex: string): number {
  const linear = (offset: number) => {
    const channel = Number.parseInt(hex.slice(offset, offset + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * linear(1) + 0.7152 * linear(3) + 0.0722 * linear(5);
  return 1.05 / (luminance + 0.05);
}

test.each(Object.entries(ACCENTS))("%s supports white button text", (_, color) => {
  expect(color).toMatch(/^#[a-f0-9]{6}$/i);
  expect(contrastOnWhite(color)).toBeGreaterThanOrEqual(4.5);
});
