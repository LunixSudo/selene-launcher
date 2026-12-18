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
