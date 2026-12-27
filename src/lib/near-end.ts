import type { Attachment } from "svelte/attachments";

/** How close to the bottom to start loading the next page. */
const AHEAD_PX = 800;

export function scrollParent(node: HTMLElement): HTMLElement | null {
  for (let parent = node.parentElement; parent; parent = parent.parentElement) {
    const { overflowY } = getComputedStyle(parent);
    if (overflowY === "auto" || overflowY === "scroll") {
      return parent;
    }
  }
  return null;
}

/**
 * Calls `reached` as the element approaches the viewport so the next page loads before the player
 * reaches the bottom. Recreate it after each page with `{#key}` to keep loading if the list still
 * doesn't fill the screen.
 */
export function nearEnd(reached: () => void): Attachment<HTMLElement> {
  return (node) => {
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          reached();
        }
      },
      { root: scrollParent(node), rootMargin: `0px 0px ${AHEAD_PX}px 0px` },
    );
    observer.observe(node);
    return () => observer.disconnect();
  };
}
