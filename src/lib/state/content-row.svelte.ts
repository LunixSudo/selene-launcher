import type { InstalledFile } from "#lib/api.ts";
import { PREVIEW_ROWS } from "./installed-content.svelte.ts";

export const ROW_STEP = 58; // 56px row and its 2px gap
const GROUP_SIZE = 8;
// A full group would trigger the next batch during the folder transition on small screens.
const PREFETCH_ROWS = 4;

export function contentGroups(files: InstalledFile[], viewportHeight = Infinity) {
  // The full window height also leaves room for scrolling past the first screen.
  const first = Math.min(PREVIEW_ROWS, Math.max(GROUP_SIZE, Math.ceil(viewportHeight / ROW_STEP)));
  const groups: InstalledFile[][] = [];
  for (let i = 0; i < files.length; ) {
    const end = i === 0 ? first : i + GROUP_SIZE;
    groups.push(files.slice(i, end));
    i = end;
  }
  return groups;
}

export function hasWarning(file: InstalledFile) {
  return file.issues.length > 0 || (!file.enabled && file.fitsVersion === false);
}

export function groupNames(group: InstalledFile[], checking: boolean) {
  return group
    .map((file) => file.title?.trim().replace(/[\r\n]/g, " ") || (checking ? "" : file.fileName))
    .join("\n");
}

/** Leave distant names searchable without mounting hundreds of controls at once. */
export class ContentRows {
  private readonly pending = new WeakMap<Element, () => void>();
  private observer?: IntersectionObserver;

  defer(groupIndex: number) {
    if (groupIndex === 0) return null;
    let ready = $state(false);
    return {
      get ready() {
        return ready;
      },
      observe: (node: HTMLLIElement) => {
        this.observer ??= new IntersectionObserver(
          (entries) => {
            for (const entry of entries) {
              if (entry.isIntersecting) this.pending.get(entry.target)?.();
            }
          },
          {
            root: node.closest('[role="tabpanel"]'),
            rootMargin: `${ROW_STEP * PREFETCH_ROWS}px 0px`,
          },
        );
        const observer = this.observer;
        this.pending.set(node, () => {
          ready = true;
        });
        observer.observe(node);
        return () => {
          observer.unobserve(node);
          this.pending.delete(node);
        };
      },
    };
  }

  // Tab and Shift+Tab can move focus before the next intersection callback.
  prepareNeighbours = (event: FocusEvent) => {
    const row = event.target instanceof Element && event.target.closest("li");
    if (!row) return;
    if (row.previousElementSibling) this.pending.get(row.previousElementSibling)?.();
    if (row.nextElementSibling) this.pending.get(row.nextElementSibling)?.();
  };
}
