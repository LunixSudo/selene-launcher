import { expect, test } from "vitest";
import { BackdropPacing, backdropSize } from "./quality.ts";

const laptop = { name: "GeForce 310M", weak: true, software: false };
const desktop = { name: "RTX", weak: false, software: false };

test("a laptop window keeps its actual pixels even during playback", () => {
  expect(backdropSize(1120, 720, 1, laptop, 1)).toEqual({ width: 1120, height: 720 });
  expect(backdropSize(1120, 720, 1, laptop, 0.8)).toEqual({ width: 896, height: 576 });
});

test("high DPI respects the pixel budget without stretching a tall or wide window", () => {
  expect(backdropSize(1120, 720, 2, desktop, 1)).toEqual({ width: 2240, height: 1440 });
  expect(backdropSize(2160, 3840, 2, desktop, 1)).toEqual({ width: 1440, height: 2560 });
  expect(backdropSize(0, 0, 1, null, 1)).toEqual({ width: 1, height: 1 });
  const software = backdropSize(1920, 1080, 1, { ...laptop, software: true }, 1);
  expect(software.width).toBeLessThan(800);
  expect(software.width / software.height).toBeCloseTo(16 / 9, 2);
});

function advance(pacing: BackdropPacing, frames: number, interval: number) {
  for (let i = 0; i < frames; i++) pacing.sample(interval);
}

test("a single busy transition and a stable 30 Hz display do not lower resolution", () => {
  const pacing = new BackdropPacing(desktop);
  pacing.sample(180);
  advance(pacing, 5, 65);
  advance(pacing, 240, 1000 / 30);
  expect(pacing.detail).toBe(1);
  expect(pacing.interval).toBeCloseTo(1000 / 30);
});

test("hardware playback keeps sharp frames when first backing off under load", () => {
  const pacing = new BackdropPacing(laptop);
  expect(pacing.interval).toBeCloseTo(1000 / 30);
  for (let i = 0; i < 24; i++) {
    advance(pacing, 3, 16);
    pacing.sample(52);
  }
  expect(pacing.detail).toBe(1);
  expect(pacing.interval).toBeCloseTo(1000 / 15);
  advance(pacing, 49, 50);
  expect(pacing.detail).toBe(0.8);
  advance(pacing, 120, 16);
  expect(pacing.detail).toBeLessThan(1);
  advance(pacing, 360, 16);
  expect(pacing.detail).toBe(1);
  advance(pacing, 300, 75);
  expect(pacing.interval).toBeCloseTo(1000 / 7.5);
  expect(pacing.detail).toBeGreaterThanOrEqual(0.5);
  advance(pacing, 1900, 16);
  expect(pacing.detail).toBe(1);
  expect(pacing.interval).toBeCloseTo(1000 / 15);
  advance(pacing, 100, 16);
  expect(pacing.interval).toBeCloseTo(1000 / 30);
});

test("software renderers retain the low-power budget after recovery", () => {
  const pacing = new BackdropPacing({ ...laptop, software: true });
  expect(pacing.interval).toBeCloseTo(1000 / 15);
  advance(pacing, 140, 50);
  advance(pacing, 2000, 16);
  expect(pacing.detail).toBe(1);
  expect(pacing.interval).toBeCloseTo(1000 / 15);
});
