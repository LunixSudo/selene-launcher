import { sineInOut } from "svelte/easing";
import { fade, type TransitionConfig } from "svelte/transition";
import { motionEnabled } from "#lib/state/settings.svelte.ts";

export function imageReady(event: Event & { currentTarget: Element }) {
  event.currentTarget.setAttribute("data-ready", "");
}

export function fold(node: HTMLElement, { edge = 0 } = {}): TransitionConfig {
  if (!motionEnabled()) return { duration: 0 };
  const height = node.getBoundingClientRect().height;
  const margin = parseFloat(getComputedStyle(node).marginTop);
  const visible = Math.min(height, window.innerHeight);
  const responsive = CSS.supports("height", "calc-size(auto, size)");
  return {
    duration: height < 100 ? 175 : 280,
    easing: sineInOut,
    css: (progress, remaining) => {
      // Reserve most of the motion for the first screen, even in a library of hundreds.
      const tail = Math.max(0, 4 * progress - 3);
      const size = responsive
        ? `calc-size(auto, min(size, 100vh) * ${progress - tail} + size * ${tail})`
        : `${visible * progress + (height - visible) * tail}px`;
      const clip = `overflow: clip; height: ${size}; margin-top: ${margin * progress}px; opacity: ${1 - remaining ** 2}`;
      if (!edge) return clip;
      if (tail > 0 && height > visible) return `${clip}; mask-image: none`;
      const mask = `linear-gradient(black calc(100% - ${edge}px), transparent)`;
      return `${clip}; mask-image: ${mask}; mask-size: 100% calc(100% + ${edge * progress ** 4}px)`;
    },
  };
}

// The backdrop follows short results without resizing the scrollable list itself.
export function fitCatalog(panel: HTMLElement) {
  const viewport = panel.closest<HTMLElement>('[role="tabpanel"], .scroll');
  if (!viewport) return;
  let previous = 0;
  let animation: Animation | undefined;
  const observer = new ResizeObserver(([entry]) => {
    const height = entry?.contentRect.height ?? 0;
    if (!height) return;
    const start =
      animation?.playState === "running"
        ? parseFloat(getComputedStyle(panel, "::before").height)
        : previous;
    previous = height;
    animation?.cancel();
    if (!start || !motionEnabled() || document.hidden) return;
    const offset = panel.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
    const bottom = parseFloat(getComputedStyle(viewport).paddingBottom);
    const space = Math.max(0, viewport.clientHeight - viewport.scrollTop - offset - bottom);
    const from = Math.min(start, space);
    const to = Math.min(height, space);
    if (Math.abs(to - from) < 1) return;
    animation = panel.animate(
      { height: [`${from}px`, `${to}px`] },
      { duration: 220, easing: "cubic-bezier(0.32, 0.06, 0.22, 1)", pseudoElement: "::before" },
    );
  });
  observer.observe(panel);
  return () => {
    observer.disconnect();
    animation?.cancel();
  };
}

const painted = new WeakSet<Element>();

// A cache hit can replace the placeholder before the browser paints the first frame.
export function trackPlaceholder(node: HTMLElement) {
  const viewport = node.closest<HTMLElement>('[role="tabpanel"], .scroll');
  // Only actual rows should make the panel scroll.
  const size = new ResizeObserver(([entry]) => {
    if (!viewport || !entry) return;
    const top = node.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
    const { y, height } = entry.contentRect;
    node.style.maxHeight = `${Math.max(0, Math.floor(y + height - top))}px`;
  });
  if (viewport) {
    node.style.maxHeight = "0px";
    size.observe(viewport);
  }
  const frame = requestAnimationFrame(() => painted.add(node));
  return () => {
    cancelAnimationFrame(frame);
    size.disconnect();
  };
}

export function fadePlaceholder(node: Element) {
  if (!painted.has(node) || !motionEnabled()) return { duration: 0 };
  const opacity = Number(getComputedStyle(node).opacity);
  if (!opacity) return { duration: 0 };
  return fade(node, { duration: Math.round(110 * opacity), easing: sineInOut });
}
