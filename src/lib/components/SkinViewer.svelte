<script lang="ts">
  import type { PlayerAnimation, SkinViewer } from "skinview3d";
  import { MediaQuery } from "svelte/reactivity";
  import type { SkinVariant } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { loadTexture } from "#lib/skin-texture.ts";
  import type { SkinAnimation } from "#lib/state/settings.svelte.ts";

  let {
    skin,
    variant,
    cape,
    animation,
  }: {
    skin: string;
    variant?: SkinVariant;
    cape: string | null;
    animation: SkinAnimation;
  } = $props();

  /** How far the pointer may move for a press to still count as a click, not a turn. */
  const CLICK_SLOP = 4;
  const BOUNCE_MS = 420;
  const FRAME_MS = 1000 / 30;
  const reducedMotion = new MediaQuery("prefers-reduced-motion: reduce");

  let viewer = $state.raw<SkinViewer>();
  let animations = $state.raw<typeof import("skinview3d")>();
  let unsupported = $state(false);
  let renderedSkin = $state<string | null>(null);
  let failedSkin = $state<string | null>(null);
  let attempt = $state(0);
  const shown = $derived(renderedSkin === skin);
  let inView = $state(false);
  let foreground = $state(false);
  let contextLost = $state(false);
  const animate = $derived(shown && inView && foreground && !contextLost && !reducedMotion.current);
  let pressedAt: { x: number; y: number } | null = null;
  let bounceAt: number | null = null;

  /**
   * Loads a picture and hands it over unless a newer one was asked for meanwhile, so quick
   * hovering over capes never ends on the wrong one.
   */
  function whenLoaded(
    url: string,
    apply: (image: HTMLImageElement) => void,
    failed?: () => void,
  ): () => void {
    let stale = false;
    loadTexture(url)
      .then((image) => {
        if (!stale) {
          apply(image);
        }
      })
      .catch(() => {
        if (!stale) failed?.();
      });
    return () => {
      stale = true;
    };
  }

  function setup(canvas: HTMLCanvasElement) {
    const viewport = canvas.parentElement;
    if (!viewport) return;
    let disposed = false;
    let created: SkinViewer | undefined;
    const resize = () => {
      if (!created || !viewport.clientWidth || !viewport.clientHeight) return;
      created.setSize(viewport.clientWidth, viewport.clientHeight);
      if (shown) created.render();
    };
    const updateForeground = () => {
      foreground = !document.hidden && document.hasFocus();
    };
    const redrawRotation = () => {
      if (!animate) created?.render();
    };
    const lost = () => {
      contextLost = true;
    };
    const restored = () => {
      contextLost = false;
      created?.render();
    };
    const sizeObserver = new ResizeObserver(resize);
    const visibilityObserver = new IntersectionObserver(([entry]) => {
      inView = entry.isIntersecting;
    });
    updateForeground();
    addEventListener("focus", updateForeground);
    addEventListener("blur", updateForeground);
    document.addEventListener("visibilitychange", updateForeground);
    // three.js is large, so it only loads when someone opens the skins page.
    void import("skinview3d")
      .then((module) => {
        if (disposed) {
          return;
        }
        try {
          created = new module.SkinViewer({
            canvas,
            width: viewport.clientWidth || 1,
            height: viewport.clientHeight || 1,
            pixelRatio: 1,
            renderPaused: true,
            zoom: 0.8,
          });
        } catch {
          // Old or blocklisted graphics drivers give no WebGL context.
          unsupported = true;
          return;
        }
        created.controls.enableZoom = false;
        created.controls.enablePan = false;
        created.controls.addEventListener("change", redrawRotation);
        created.playerWrapper.rotation.y = -0.45;
        canvas.addEventListener("webglcontextlost", lost);
        canvas.addEventListener("webglcontextrestored", restored);
        sizeObserver.observe(viewport);
        visibilityObserver.observe(viewport);
        animations = module;
        viewer = created;
      })
      .catch(() => {
        if (!disposed) unsupported = true;
      });
    return () => {
      disposed = true;
      removeEventListener("focus", updateForeground);
      removeEventListener("blur", updateForeground);
      document.removeEventListener("visibilitychange", updateForeground);
      sizeObserver.disconnect();
      visibilityObserver.disconnect();
      created?.canvas.removeEventListener("webglcontextlost", lost);
      created?.canvas.removeEventListener("webglcontextrestored", restored);
      created?.controls.removeEventListener("change", redrawRotation);
      created?.dispose();
      // The browser keeps only a few WebGL contexts and drops the oldest, often the app's
      // background, so this one is let go now instead of whenever it is collected.
      created?.renderer.forceContextLoss();
    };
  }

  // Advance by elapsed time so a slower GPU can skip frames without slowing the movement.
  $effect(() => {
    const current = viewer;
    if (!current || !animate) return;
    let previous = performance.now();
    let next = previous;
    const draw = (now: number) => {
      frame = requestAnimationFrame(draw);
      if (now < next) return;
      next = now + FRAME_MS - ((now - next) % FRAME_MS);
      current.animation?.update(current.playerObject, Math.min(now - previous, 100) / 1000);
      previous = now;
      if (bounceAt !== null) {
        const progress = Math.min(1, (now - bounceAt) / BOUNCE_MS);
        const height = Math.sin(progress * Math.PI);
        const wave = height * (1 - progress);
        current.playerWrapper.scale.set(1 + wave * 0.12, 1 - wave * 0.1, 1 + wave * 0.12);
        current.playerWrapper.position.y = height * 3;
        if (progress === 1) bounceAt = null;
      }
      current.controls.update();
      current.render();
    };
    let frame = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(frame);
      bounceAt = null;
      current.playerWrapper.scale.set(1, 1, 1);
      current.playerWrapper.position.y = 0;
    };
  });

  $effect(() => {
    const module = animations;
    if (!viewer || !module) {
      return;
    }
    const still = reducedMotion.current;
    const created: Record<SkinAnimation, () => PlayerAnimation> = {
      idle: () => new module.IdleAnimation(),
      walk: () => new module.WalkingAnimation(),
      run: () => new module.RunningAnimation(),
      fly: () => new module.FlyingAnimation(),
      wave: () => new module.WaveAnimation(),
    };
    const playing = still ? null : created[animation]();
    if (playing && animation === "walk") {
      playing.speed = 0.6;
    }
    viewer.animation = playing;
    viewer.controls.enableDamping = !still;
    viewer.controls.dampingFactor = 0.18;
    if (shown) viewer.render();
  });

  $effect(() => {
    const current = viewer;
    const model = variant === "classic" ? "default" : (variant ?? "auto-detect");
    const url = skin;
    // Retrying a failed texture keeps the existing WebGL context and camera position.
    void attempt;
    return whenLoaded(
      url,
      (image) => {
        if (!current) return;
        current.loadSkin(image, { model });
        // A skin dropped from Explorer arrives while the window is still in the background.
        current.render();
        // Fades in once dressed, instead of flashing the default skin first.
        renderedSkin = url;
        failedSkin = null;
      },
      () => {
        failedSkin = url;
      },
    );
  });

  $effect(() => {
    if (!viewer) {
      return;
    }
    // Flying looks right with wings, the way the game shows a cape on an elytra.
    const backEquipment = animation === "fly" ? "elytra" : "cape";
    if (!cape) {
      viewer.resetCape();
      viewer.render();
      return;
    }
    return whenLoaded(cape, (image) => {
      viewer?.loadCape(image, { backEquipment });
      viewer?.render();
    });
  });

  function press(event: PointerEvent) {
    pressedAt = { x: event.clientX, y: event.clientY };
  }

  /** A click that did not turn the player makes it hop, like a poke. */
  function release(event: PointerEvent) {
    const start = pressedAt;
    pressedAt = null;
    if (
      !start ||
      !animate ||
      Math.hypot(event.clientX - start.x, event.clientY - start.y) > CLICK_SLOP
    ) {
      return;
    }
    bounceAt = performance.now();
  }
</script>

{#if unsupported}
  <p class="unsupported">{t("skins.noPreview")}</p>
{:else}
  <div class="viewer-slot">
    <div class="viewer" class:shown>
      <canvas
        {@attach setup}
        onpointerdown={press}
        onpointerup={release}
        onpointercancel={() => (pressedAt = null)}
      ></canvas>
    </div>
    {#if failedSkin === skin && !shown}
      <div class="texture-error">
        <span role="status">{t("skins.textureError")}</span>
        <button
          type="button"
          class="pill-button"
          onclick={() => {
            failedSkin = null;
            attempt++;
          }}
        >
          {t("account.retry")}
        </button>
      </div>
    {/if}
  </div>
  <p class="hint">{t("skins.dragHint")}</p>
{/if}

<style>
  .viewer-slot {
    display: grid;
    place-items: center;
    width: 100%;
    min-height: 0;
  }

  .viewer,
  .texture-error {
    grid-area: 1 / 1;
  }

  .texture-error {
    z-index: 1;
    display: grid;
    justify-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }

  .viewer {
    position: relative;
    width: min(260px, 100%);
    height: 100%;
    max-height: 360px;
    opacity: 0;
    transition: opacity 100ms ease-out;
  }

  .viewer.shown {
    opacity: 1;
  }

  canvas {
    position: absolute;
    inset: 0;
    cursor: grab;
    touch-action: none;
  }

  .hint {
    margin: -6px 0 0;
    color: var(--text-muted);
    font-size: 12px;
  }

  canvas:active {
    cursor: grabbing;
  }

  .unsupported {
    max-width: 260px;
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }
</style>
