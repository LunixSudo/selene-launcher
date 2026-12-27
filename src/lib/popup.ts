import { cubicOut } from "svelte/easing";
import type { TransitionConfig } from "svelte/transition";
import { motionEnabled } from "#lib/state/settings.svelte.ts";

// Transformed ancestors clip fixed menus. Keep the menu inside the active dialog.
export function mountPopup(node: HTMLElement) {
  (node.closest("dialog") ?? document.body).append(node);
  return () => node.remove();
}

// Use one reversible transition so the active panel keeps focus and clicks. A separate translate
// keeps centered menus and menus that open upwards aligned.
export function popup(_node: Element, params?: number | Record<string, never>): TransitionConfig {
  if (!motionEnabled()) return { duration: 0 };
  // Svelte passes an empty object when transition:popup has no arguments.
  const offset = typeof params === "number" ? params : -5;
  return {
    duration: 180,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; translate: 0 ${u * offset}px`,
  };
}
