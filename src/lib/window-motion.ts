import type { Window } from "@tauri-apps/api/window";
import { MAX_FPS } from "./frame-timing.ts";

type Action = "close" | "minimize";

function departure(action: Action) {
  const close = action === "close";
  const duration = close ? 150 : 100;
  const frames = Math.round((MAX_FPS * duration) / 1000);
  return {
    keyframes: [
      { transform: "none", opacity: 1, easing: "cubic-bezier(.36, 0, .52, 1)" },
      {
        transform: close ? "translateY(2.5%) scale(.94)" : "translateY(5%) scale(.915)",
        opacity: close ? 0 : 0.48,
      },
    ],
    options: { duration, fill: "forwards", easing: `steps(${frames}, end)` } as const,
  };
}

// A backgrounded WebView can pause the compositor before the animation finishes.
async function play(action: Action) {
  const root = document.documentElement;
  if (document.hidden || root.dataset.motion !== "on" || !document.hasFocus()) return;
  const surface = document.querySelector<HTMLElement>(".app, .editor-host");
  if (!surface?.animate) return;
  const { keyframes, options } = departure(action);
  let animation: Animation;
  try {
    animation = surface.animate(keyframes, options);
  } catch {
    return;
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, options.duration + 65);
  });
  await Promise.race([animation.finished, timeout]).catch(() => undefined);
  clearTimeout(timer);
  return animation;
}

let minimizing = false;

export async function minimize(window: Window) {
  if (minimizing) return;
  minimizing = true;
  let animation: Animation | undefined;
  try {
    animation = await play("minimize");
    await window.minimize();
  } finally {
    animation?.cancel();
    minimizing = false;
  }
}

export function listenForClose(window: Window) {
  let closing = false;
  const off = window.onCloseRequested(async (event) => {
    if (closing) {
      event.preventDefault();
      return;
    }
    closing = true;
    const animation = await play("close");
    // Tauri destroys the window after the callback returns. If the OS vetoes
    // closing, restore the content without requiring another focus event.
    if (animation)
      setTimeout(() => {
        animation.cancel();
        closing = false;
      }, 350);
    else closing = false;
  });
  return () => {
    void off.then((stop) => stop());
  };
}
