import type { AfterNavigate } from "$app/navigation";

export function instanceHref(id: string) {
  return `/instance/${encodeURIComponent(id)}`;
}

/** How many pages the player can go back without leaving the launcher. */
let depth = 0;

/** Call from the root layout's `afterNavigate`. */
export function trackNavigation(navigation: AfterNavigate) {
  const { from, to } = navigation;
  if (navigation.type === "enter" || !from || !to) {
    return;
  }
  if (navigation.type === "popstate") {
    depth = Math.max(0, depth + navigation.delta);
  } else if (from.url.href !== to.url.href) {
    depth += 1;
  }
}

/**
 * Goes back one entry in browser history. Repeated presses can take the player all the way home
 * without bouncing between two pages. Returns false if there's no earlier page.
 */
export function goBack(destination?: string): boolean {
  const navigation = window.navigation;
  const current = navigation?.currentEntry;
  if (current) {
    if (!navigation.canGoBack) return false;
    if (
      destination &&
      navigation.entries()[current.index - 1]?.url !== new URL(destination, location.href).href
    )
      return false;
  } else if (depth === 0 || destination) {
    return false;
  }
  history.back();
  return true;
}
