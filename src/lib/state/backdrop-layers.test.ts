import { expect, test } from "vitest";
import { BackdropLayers } from "./backdrop-layers.svelte.ts";

test("rapid selection finishes the current blend and skips intermediate scenes", () => {
  const layers = new BackdropLayers({ kind: "aurora" });
  layers.show({ kind: "stars" }, false);
  layers.show({ kind: "waves" }, false);
  layers.show({ kind: "dunes" }, false);
  expect(layers.current.kind).toBe("stars");
  layers.finish();
  expect(layers.current.kind).toBe("dunes");
  layers.finish();
  expect(layers.current.kind).toBe("dunes");
});

test("returning to the incoming scene keeps its canvas", () => {
  const layers = new BackdropLayers({ kind: "aurora" });
  layers.show({ kind: "stars" }, false);
  const stars = layers.current;
  layers.show({ kind: "aurora" }, false);
  layers.show({ kind: "stars" }, false);
  layers.finish();
  expect(layers.current).toBe(stars);
  layers.show({ kind: "stars", cover: "other instance" }, false);
  expect(layers.current).toBe(stars);
});

test("switching to a still cover drops pending work and follows the selected instance", () => {
  const layers = new BackdropLayers({ kind: "stars" });
  layers.show({ kind: "aurora" }, false);
  layers.show({ kind: "waves" }, false);
  layers.show({ kind: "cover", cover: "one" }, true);
  layers.finish();
  expect(layers.current.cover).toBe("one");
  layers.show({ kind: "cover", cover: "two" }, true);
  expect(layers.current.cover).toBe("two");
});

test("mirroring a scene keeps the original layer until the blend ends", () => {
  const layers = new BackdropLayers({ kind: "rays" });
  const forest = layers.current;
  layers.show({ kind: "rays", mirror: true }, false);
  const reflection = layers.current;
  expect(reflection).not.toBe(forest);
  expect(reflection.mirror).toBe(true);
  layers.show({ kind: "rays" }, false);
  expect(layers.current).toBe(reflection);
  layers.finish();
  expect(layers.current.mirror).not.toBe(true);
});

test("editing a colour reuses the canvas and cancelling blends back to the saved hue", () => {
  const saved = { kind: "bokeh", hue: 80, speed: 110 } as const;
  const layers = new BackdropLayers(saved);
  const original = layers.key;
  layers.show({ ...saved, hue: 100, editing: true }, false);
  layers.show({ ...saved, hue: 135, speed: 75, editing: true }, false);
  expect(layers.key).toBe(original);
  expect(layers.current.hue).toBe(135);
  expect(layers.current.speed).toBe(75);
  layers.show(saved, false);
  expect(layers.key).not.toBe(original);
  expect(layers.current.hue).toBe(80);
});

test("a speed change is seamless, but two colour variations of the same scene blend", () => {
  const layers = new BackdropLayers({ kind: "tide" });
  const base = layers.key;
  layers.show({ kind: "tide", hue: 0, speed: 75 }, false);
  expect(layers.key).toBe(base);
  expect(layers.current.speed).toBe(75);
  layers.show({ kind: "tide", hue: 72 }, false);
  expect(layers.key).not.toBe(base);
  layers.show({ kind: "tide", hue: -118 }, false);
  expect(layers.current.hue).toBe(72);
  layers.finish();
  expect(layers.current.hue).toBe(-118);
});
