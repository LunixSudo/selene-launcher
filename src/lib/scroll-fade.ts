import type { Attachment } from "svelte/attachments";
import { settings } from "./state/settings.svelte.ts";

const FADE_PX = 28;

/**
 * Fades the edges of a scrolling area where content is hidden past them, instead of cutting
 * it off. Pair with the `scroll-fade` mask in global.css.
 */
export const scrollFade: Attachment<HTMLElement> = (node) => {
  if (!settings.scrollFade) return;
  node.classList.add("scroll-fade");
  let top = -1;
  let bottom = -1;
  const update = () => {
    // Grows with the hidden part instead of switching on, which would make the edge jump.
    const offset = node.scrollTop;
    const above = Math.min(Math.max(offset, 0), FADE_PX);
    const below = Math.min(Math.max(node.scrollHeight - node.clientHeight - offset, 0), FADE_PX);
    if (above !== top) {
      top = above;
      node.style.setProperty("--fade-top", `${top}px`);
    }
    if (below !== bottom) {
      bottom = below;
      node.style.setProperty("--fade-bottom", `${bottom}px`);
    }
  };

  let frame = 0;
  const schedule = () => {
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0;
        update();
      });
    }
  };
  // ResizeObserver runs after layout, while the mask can still catch this paint.
  const resize = new ResizeObserver(update);
  resize.observe(node);
  for (const child of node.children) {
    resize.observe(child);
  }
  const mutations = new MutationObserver((records) => {
    for (const record of records) {
      for (const child of record.removedNodes) {
        if (child instanceof Element) resize.unobserve(child);
      }
      for (const child of record.addedNodes) {
        if (child instanceof Element) resize.observe(child);
      }
    }
    schedule();
  });
  mutations.observe(node, { childList: true });
  node.addEventListener("scroll", schedule, { passive: true });
  update();

  return () => {
    cancelAnimationFrame(frame);
    resize.disconnect();
    mutations.disconnect();
    node.removeEventListener("scroll", schedule);
    node.classList.remove("scroll-fade");
    node.style.removeProperty("--fade-top");
    node.style.removeProperty("--fade-bottom");
  };
};
