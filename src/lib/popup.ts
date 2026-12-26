import { cubicOut } from "svelte/easing";
import type { TransitionConfig } from "svelte/transition";
import { motionEnabled } from "#lib/state/settings.svelte.ts";

// Transformed ancestors clip fixed menus. Keep them inside the active dialog.
export function mountPopup(node: HTMLElement) {
  (node.closest("dialog") ?? document.body).append(node);
  return () => node.remove();
}

// A single reversible transition keeps focus and click handling on the active panel.
// Independent translate preserves the alignment of centred and upward-opening menus.
export function popup(_node: Element, params?: number | Record<string, never>): TransitionConfig {
  if (!motionEnabled()) return { duration: 0 };
  // Svelte passes an empty object when transition:popup has no parameters.
  const offset = typeof params === "number" ? params : -5;
  return {
    duration: 180,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; translate: 0 ${u * offset}px`,
  };
}
