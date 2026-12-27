import { settings } from "./state/settings.svelte.ts";

const FADE_PX = 28;

/**
 * Fades an edge only when more content sits past it. Use with the `scroll-fade` mask in global.css.
 */
export function scrollFade(node: HTMLElement, position?: { top: number }) {
  const fade = settings.scrollFade;
  if (!fade && !position) return;
  let unwatch: (() => void) | undefined;
  let pending = position?.top ?? 0;
  let placed = 0;
  if (position && !pending) node.scrollTop = 0;
  let top = 0;
  let bottom = 0;
  const update = () => {
    // The list may need to finish loading its files before we can scroll back to the saved
    // position.
    if (pending && node.clientHeight) {
      node.scrollTop = pending;
      placed = node.scrollTop;
      if (placed >= pending - 1) {
        pending = 0;
        if (!fade) stopWatching();
      }
    }
    if (!fade) return;
    // Grow the fade with the hidden area so the edge doesn't jump.
    const offset = node.scrollTop;
    const above = Math.min(Math.max(offset, 0), FADE_PX);
    const below = Math.min(Math.max(node.scrollHeight - node.clientHeight - offset, 0), FADE_PX);
    const previous = top > 0 || bottom > 0;
    const clipped = above > 0 || below > 0;
    if (previous !== clipped) node.classList.toggle("scroll-fade", clipped);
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
  function stopWatching() {
    cancelAnimationFrame(frame);
    unwatch?.();
    unwatch = undefined;
  }

  const schedule = () => {
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0;
        update();
      });
    }
  };
  const onScroll = () => {
    if (position && node.clientHeight && (!pending || placed !== node.scrollTop)) {
      if (pending && !fade) stopWatching();
      pending = 0;
      position.top = node.scrollTop;
    }
    if (fade) schedule();
  };
  node.addEventListener("scroll", onScroll, { passive: true });
  if (fade || pending) unwatch = watchContent(node, update, schedule);

  return () => {
    stopWatching();
    node.removeEventListener("scroll", onScroll);
    node.classList.remove("scroll-fade");
    node.style.removeProperty("--fade-top");
    node.style.removeProperty("--fade-bottom");
  };
}

function watchContent(node: HTMLElement, update: () => void, schedule: () => void) {
  // ResizeObserver runs after layout, early enough to update the mask for this frame.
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
  return () => {
    resize.disconnect();
    mutations.disconnect();
  };
}
