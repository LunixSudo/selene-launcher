import { motionEnabled } from "#lib/state/settings.svelte.ts";

/** Measure only on a selection change. The marker rides with its label when fonts or widths change. */
export function selectionMotion() {
  let previous: HTMLElement | undefined;
  let flight: Animation | undefined;

  return (selected: boolean) => {
    if (!selected) return;

    return (marker: HTMLElement) => {
      const origin = previous;
      previous = marker;
      if (!motionEnabled() || !origin?.isConnected || origin === marker) {
        flight?.cancel();
        return;
      }

      // On a second click mid-flight, pick up at the visible position of the moving marker.
      const from = origin.getBoundingClientRect();
      flight?.cancel();
      const to = marker.getBoundingClientRect();
      if (!from.width || !to.width || Math.abs(from.top - to.top) > 2) return;

      flight = marker.animate(
        [
          { transform: `translateX(${from.left - to.left}px) scaleX(${from.width / to.width})` },
          { transform: "none" },
        ],
        { duration: 245, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
      );
    };
  };
}
