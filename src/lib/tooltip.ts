import type { Attachment } from "svelte/attachments";

const DELAY_MS = 450;
const GAP = 8;
const MARGIN = 8;
let closeActive: (() => void) | undefined;

function clipped(element: Element): boolean {
  return (
    element instanceof HTMLElement &&
    element.scrollWidth > element.clientWidth &&
    !element.classList.contains("sr-only")
  );
}

/** Check the current layout only when a label is about to be shown. */
export function overflowTooltip(text: string, caption?: string): Attachment<HTMLElement> {
  return tooltip(text, (node) => {
    if (caption && !node.querySelector(caption)?.getClientRects().length) {
      return true;
    }
    if (clipped(node)) return true;
    for (const part of node.querySelectorAll("*")) {
      if (clipped(part)) return true;
    }
    return false;
  });
}

export function tooltip(
  text: string,
  shouldShow?: (node: HTMLElement) => boolean,
): Attachment<HTMLElement> {
  return (node) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let tip: HTMLDivElement | null = null;

    const dismiss = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        hide();
      }
    };

    const show = () => {
      if (!text || tip || (shouldShow && !shouldShow(node))) {
        return;
      }
      closeActive?.();
      closeActive = hide;
      tip = document.createElement("div");
      tip.className = "tooltip";
      tip.setAttribute("role", "tooltip");
      tip.textContent = text;
      // Inside a modal dialog only the top layer is visible.
      (node.closest("dialog") ?? document.body).append(tip);
      window.addEventListener("resize", hide);
      window.addEventListener("scroll", hide, true);
      window.addEventListener("keydown", dismiss);

      const anchor = node.getBoundingClientRect();
      const box = tip.getBoundingClientRect();
      const below = anchor.bottom + GAP + box.height <= window.innerHeight - MARGIN;
      const left = Math.min(
        Math.max(anchor.left + anchor.width / 2 - box.width / 2, MARGIN),
        window.innerWidth - box.width - MARGIN,
      );
      tip.style.left = `${left}px`;
      tip.style.top = `${below ? anchor.bottom + GAP : anchor.top - GAP - box.height}px`;
    };

    const hide = () => {
      clearTimeout(timer);
      if (!tip) {
        return;
      }
      closeActive = undefined;
      window.removeEventListener("resize", hide);
      window.removeEventListener("scroll", hide, true);
      window.removeEventListener("keydown", dismiss);
      tip.remove();
      tip = null;
    };

    const enter = () => {
      clearTimeout(timer);
      timer = setTimeout(show, DELAY_MS);
    };

    const focus = (event: FocusEvent) => {
      if (event.target instanceof HTMLElement && event.target.matches(":focus-visible")) {
        show();
      }
    };

    node.addEventListener("pointerenter", enter);
    node.addEventListener("pointerleave", hide);
    node.addEventListener("pointerdown", hide);
    node.addEventListener("focusin", focus);
    node.addEventListener("focusout", hide);
    return () => {
      hide();
      node.removeEventListener("pointerenter", enter);
      node.removeEventListener("pointerleave", hide);
      node.removeEventListener("pointerdown", hide);
      node.removeEventListener("focusin", focus);
      node.removeEventListener("focusout", hide);
    };
  };
}
