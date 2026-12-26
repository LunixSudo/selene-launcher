import { expect, test, vi } from "vitest";
import { popup } from "./popup.ts";
import { motionEnabled } from "./state/settings.svelte.ts";

vi.mock("./state/settings.svelte.ts", () => ({ motionEnabled: vi.fn(() => true) }));

test("menus without explicit transition parameters start at a finite offset", () => {
  const node = {} as Element;
  for (const [params, offset] of [
    [{}, -5],
    [undefined, -5],
    [0, 0],
    [4, 4],
    [-4, -4],
  ] as const) {
    const animation = popup(node, params);
    expect(animation.css?.(0, 1)).toContain(`translate: 0 ${offset}px`);
    expect(animation.css?.(1, 0)).toContain("translate: 0 0px");
  }
  vi.mocked(motionEnabled).mockReturnValueOnce(false);
  expect(popup(node, {})).toEqual({ duration: 0 });
});
