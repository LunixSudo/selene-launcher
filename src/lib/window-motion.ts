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

// The WebView can pause the compositor mid-animation when the window loses focus.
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

export function listenForClose(window: Window, canClose?: () => Promise<boolean>) {
  let closing = false;
  const off = window.onCloseRequested(async (event) => {
    if (closing) {
      event.preventDefault();
      return;
    }
    closing = true;
    const surface = document.querySelector<HTMLElement>(".app");
    const inert = surface?.inert ?? false;
    if (surface) surface.inert = true;
    const restore = () => {
      closing = false;
      if (surface) surface.inert = inert;
    };
    if (canClose && !(await canClose().catch(() => false))) {
      event.preventDefault();
      restore();
      return;
    }
    const animation = await play("close");
    if (!animation) {
      restore();
      return;
    }
    // Make the window usable again if the OS cancels the close.
    setTimeout(() => {
      animation.cancel();
      restore();
    }, 350);
  });
  return () => {
    void off.then((stop) => stop()).catch(() => {});
  };
}
