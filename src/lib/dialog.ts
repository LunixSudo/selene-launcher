const OPEN_MS = 220;

/**
 * Newer webviews can reverse a closing dialog with a CSS top-layer transition. On older ones, wait
 * for the first expensive frame of backdrop blur before fading in.
 */
export function openModal(dialog: HTMLDialogElement) {
  if (
    CSS.supports("overlay: auto") ||
    document.documentElement.dataset.motion !== "on" ||
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  ) {
    dialog.showModal();
    return;
  }
  dialog.classList.add("opening");
  dialog.showModal();
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      if (!dialog.open || !dialog.isConnected) {
        dialog.classList.remove("opening");
        return;
      }
      const timing = { duration: OPEN_MS, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" };
      dialog.animate(
        [
          { opacity: 0, transform: "translateY(10px)" },
          { opacity: 1, transform: "none" },
        ],
        timing,
      );
      dialog.animate([{ opacity: 0 }, { opacity: 1 }], { ...timing, pseudoElement: "::backdrop" });
      dialog.classList.remove("opening");
    }),
  );
}
