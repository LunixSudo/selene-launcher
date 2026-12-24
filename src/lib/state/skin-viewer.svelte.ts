import type { SkinVariant } from "#lib/api.ts";
import type { SkinRenderer } from "#lib/skin-renderer.ts";
import { watchTexture } from "#lib/skin-texture.ts";
import { motionEnabled, type SkinAnimation } from "./settings.svelte.ts";

export interface SkinView {
  skin: string;
  variant?: SkinVariant;
  cape: string | null;
  animation: SkinAnimation;
}

type StartupError = "skins.previewError" | "skins.noPreview";

export function createSkinPreview(read: () => SkinView) {
  let renderer = $state.raw<SkinRenderer>();
  let startupError = $state<StartupError | null>(null);
  let skinFailed = $state(false);
  let capeFailed = $state(false);
  let session = $state(0);
  let skinRetry = $state(0);
  let capeRetry = $state(0);
  let rendered = $state<string | null>(null);
  const shown = $derived(rendered === read().skin && !skinFailed);
  let visible = $state(false);
  let foreground = $state(false);
  let pressedAt: { x: number; y: number } | null = null;

  function mount(canvas: HTMLCanvasElement) {
    const viewport = canvas.parentElement;
    if (!viewport) return;
    let disposed = false;
    let current: SkinRenderer | undefined;
    const focus = () => {
      foreground = !document.hidden && document.hasFocus();
    };
    const size = new ResizeObserver(() => {
      current?.resize(viewport.clientWidth, viewport.clientHeight);
    });
    const visibility = new IntersectionObserver((entries) => {
      const entry = entries.at(-1);
      if (entry && !disposed) visible = entry.isIntersecting;
    });

    void import("#lib/skin-renderer.ts")
      .then(({ SkinRenderer }) => {
        if (disposed) return;
        try {
          current = new SkinRenderer(canvas, viewport.clientWidth || 1, viewport.clientHeight || 1);
        } catch {
          const gl = canvas.getContext("webgl2") ?? canvas.getContext("webgl");
          startupError = gl ? "skins.previewError" : "skins.noPreview";
          return;
        }
        focus();
        addEventListener("focus", focus);
        addEventListener("blur", focus);
        document.addEventListener("visibilitychange", focus);
        size.observe(viewport);
        visibility.observe(viewport);
        renderer = current;
      })
      .catch(() => {
        if (!disposed) startupError = "skins.previewError";
      });
    return () => {
      disposed = true;
      removeEventListener("focus", focus);
      removeEventListener("blur", focus);
      document.removeEventListener("visibilitychange", focus);
      size.disconnect();
      visibility.disconnect();
      if (renderer === current) {
        renderer = undefined;
        rendered = null;
        visible = false;
        foreground = false;
        pressedAt = null;
      }
      current?.dispose();
    };
  }

  $effect(() => {
    const current = renderer;
    if (!current) return;
    const { skin, variant } = read();
    void skinRetry;
    skinFailed = false;
    return watchTexture(
      skin,
      (image) =>
        current.skin(image, variant, () => {
          rendered = skin;
          skinFailed = false;
        }),
      () => {
        skinFailed = true;
      },
    );
  });

  $effect(() => {
    const current = renderer;
    if (!current) return;
    const { cape } = read();
    void capeRetry;
    capeFailed = false;
    current.cape(null);
    if (!cape) return;
    return watchTexture(
      cape,
      (image) => {
        current.cape(image);
        capeFailed = false;
      },
      () => {
        capeFailed = true;
      },
    );
  });

  $effect(() => renderer?.pose(read().animation, !motionEnabled()));
  $effect(() => renderer?.play(shown && visible && foreground && motionEnabled()));

  return {
    mount,
    get session() {
      return session;
    },
    get shown() {
      return shown;
    },
    get error() {
      return startupError ?? (skinFailed ? "skins.textureError" : null);
    },
    get capeFailed() {
      return capeFailed;
    },
    retry() {
      if (startupError) {
        startupError = null;
        session++;
      } else if (skinFailed) skinRetry++;
      else if (capeFailed) capeRetry++;
    },
    turn(direction: -1 | 1) {
      renderer?.turn(direction);
    },
    press(event: PointerEvent) {
      pressedAt = { x: event.clientX, y: event.clientY };
    },
    cancel() {
      pressedAt = null;
    },
    release(event: PointerEvent) {
      const start = pressedAt;
      pressedAt = null;
      if (start && Math.hypot(event.clientX - start.x, event.clientY - start.y) <= 4) {
        renderer?.hop();
      }
    },
  };
}
