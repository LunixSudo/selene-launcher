import { afterEach, expect, test, vi } from "vitest";
import type { InstalledFile } from "#lib/api.ts";
import { ContentRows, contentGroups, groupNames, hasWarning } from "./content-row.svelte.ts";
import { PREVIEW_ROWS } from "./installed-content.svelte.ts";

function addon(index: number): InstalledFile {
  return {
    fileName: `file-${index}.jar`,
    sha1: String(index),
    size: 12,
    enabled: true,
    title: null,
    iconUrl: null,
    project: null,
    versionNumber: null,
    fitsVersion: null,
    issues: [],
  };
}

test("the first screen stays together and checking files does not move group boundaries", () => {
  const files = Array.from({ length: 500 }, (_, i) => addon(i));
  const initial = contentGroups(files);
  for (let i = 2; i < files.length; i += 8) {
    files[i].enabled = false;
    files[i].fitsVersion = false;
  }
  const groups = contentGroups(files);
  expect(groups[0]).toEqual(files.slice(0, PREVIEW_ROWS));
  expect(groups.flat()).toEqual(files);
  expect(groups).toEqual(initial);
  expect(groups.flat().filter(hasWarning)).toHaveLength(63);
  expect(contentGroups([])).toEqual([]);
});

test("short windows keep cached names without mounting all their controls", () => {
  const files = Array.from({ length: 60 }, (_, i) => addon(i));
  const cached = files.slice(0, PREVIEW_ROWS);
  for (const height of [0, 580, 720, 900, 1080, 2160]) {
    const groups = contentGroups(files, height);
    expect(groups.flat()).toEqual(files);
    expect(groups[0]).toEqual(contentGroups(cached, height)[0]);
    expect(groups[0].length).toBeGreaterThan(0);
    expect(groups[0].length).toBeLessThanOrEqual(PREVIEW_ROWS);
  }
  expect(contentGroups(files, 720)[0]).toHaveLength(13);
  expect(contentGroups(files, 2160)[0]).toHaveLength(PREVIEW_ROWS);
});

test("pending groups keep each name searchable on one line and hide unknown names while checking", () => {
  const first = addon(1);
  first.title = "My\nMod";
  expect(groupNames([first, addon(2)], true)).toBe("My Mod\n");
  expect(groupNames([first, addon(2)], false)).toBe("My Mod\nfile-2.jar");
  const last = contentGroups(Array.from({ length: PREVIEW_ROWS + 1 }, (_, i) => addon(i))).at(-1);
  expect(last).toHaveLength(1);
});

test("render a group with warnings immediately even when its controls are far offscreen", () => {
  const group = Array.from({ length: 7 }, (_, i) => addon(i));
  expect(group.some(hasWarning)).toBe(false);
  group[3].issues = [
    { kind: "requires", title: "Library", project: { source: "modrinth", id: "lib" } },
  ];
  expect(group.some(hasWarning)).toBe(true);
});

class Row {
  previousElementSibling?: Row;
  nextElementSibling?: Row;

  closest(selector: string) {
    return selector === "li" ? this : panel;
  }
}

const panel = {};

afterEach(() => {
  vi.unstubAllGlobals();
});

test("keyboard neighbours become interactive even before the panel has scrolled", () => {
  vi.stubGlobal("Element", Row);
  const observe = vi.fn();
  const unobserve = vi.fn();
  const callbacks: ((entries: { target: Row; isIntersecting: boolean }[]) => void)[] = [];
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      observe = observe;
      unobserve = unobserve;

      constructor(callback: (typeof callbacks)[number], options: IntersectionObserverInit) {
        expect(options.root).toBe(panel);
        callbacks.push(callback);
      }
    },
  );
  const rows = new ContentRows();
  expect(rows.defer(0)).toBeNull();
  const controls = Array.from({ length: 4 }, (_, i) => {
    const row = rows.defer(i + 1);
    if (!row) throw new Error("expected a deferred group");
    const node = new Row();
    return { row, node, stop: row.observe(node as unknown as HTMLLIElement) };
  });
  const active = new Row();
  active.previousElementSibling = controls[0].node;
  active.nextElementSibling = controls[1].node;
  rows.prepareNeighbours({ target: active } as unknown as FocusEvent);
  expect(controls.map(({ row }) => row.ready)).toEqual([true, true, false, false]);
  controls[3].stop();
  expect(callbacks).toHaveLength(1);
  callbacks[0]([
    { target: controls[2].node, isIntersecting: true },
    { target: controls[3].node, isIntersecting: true },
  ]);
  expect(controls.map(({ row }) => row.ready)).toEqual([true, true, true, false]);
  for (const { stop } of controls.slice(0, 3)) stop();
  expect(unobserve).toHaveBeenCalledTimes(4);
});
