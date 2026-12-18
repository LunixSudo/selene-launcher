<script lang="ts">
  import { untrack } from "svelte";
  import { sineInOut } from "svelte/easing";
  import { fade } from "svelte/transition";
  import { drawShader, isShader, stillImage } from "#lib/backdrops.ts";
  import { detectGpu } from "#lib/gpu.ts";
  import { drawStars } from "#lib/stars.ts";
  import { type BackdropLayer, BackdropLayers } from "#lib/state/backdrop-layers.svelte.ts";
  import {
    backdropDesign,
    backdropPreview as preview,
  } from "#lib/state/backdrop-preview.svelte.ts";
  import { currentTheme } from "#lib/state/settings.svelte.ts";

  let { still = false, ...requested }: BackdropLayer & { still?: boolean } = $props();
  const design = $derived(
    preview.active && preview.draft ? preview.draft : backdropDesign(requested.kind),
  );
  const layer = $derived({ ...requested, kind: design?.shader ?? requested.kind });
  const layers = new BackdropLayers(untrack(() => layer));
  const { kind, cover, scene } = $derived(layers.current);
  const variant = $derived(design?.shader === kind ? design : null);

  $effect.pre(() => layers.show(layer, still));

  function mountCanvas(canvas: HTMLCanvasElement) {
    return untrack(() => {
      if (kind === "stars" && !detectGpu()) {
        canvas.classList.add("starlight");
        return drawStars(canvas);
      }
      if (isShader(kind)) return drawShader(canvas, kind);
    });
  }
</script>

<div class="scenery" aria-hidden="true">
  {#key layers.current}
    <div
      class={["backdrop", kind, { still }]}
      style:--poster={isShader(kind) ? `url(${stillImage(kind, currentTheme())})` : undefined}
      style:--tint={variant?.hue ? `hue-rotate(${variant.hue}deg)` : undefined}
      style:transform={variant?.mirror ? "scaleX(-1)" : undefined}
      onintroend={() => layers.finish()}
      transition:fade={{ duration: still ? 0 : 280, easing: sineInOut }}
    >
      {#if kind !== "cover" && kind !== "none"}
        <canvas
          data-still={still || undefined}
          data-speed={variant?.speed}
          data-hue={variant?.hue}
          {@attach mountCanvas}
        ></canvas>
      {:else if kind === "cover" && scene}
        <img class="scene" src={scene.src} style:object-position={scene.focus} alt="">
      {:else if kind === "cover" && cover}
        <span class="gradient" style:background-image={cover}></span>
      {/if}
    </div>
  {/key}
</div>

<style>
  .scenery {
    position: fixed;
    inset: 0;
    z-index: 0;
    isolation: isolate;
    overflow: hidden;
    pointer-events: none;
  }

  .backdrop {
    position: absolute;
    inset: 0;
  }

  /* Add the two fading layers inside this stack so the desktop doesn't flash through. */
  .backdrop:not(:only-child) {
    mix-blend-mode: plus-lighter;
  }

  canvas {
    width: 100%;
    height: 100%;
    color: var(--text);
  }

  canvas:global(.starlight),
  .backdrop:has(> canvas:global([hidden])) {
    background: var(--background) var(--poster) center / cover no-repeat;
    filter: var(--tint, none);
  }

  .gradient,
  .scene {
    position: absolute;
    top: 0;
    left: 0;
    animation: drift 90s ease-in-out infinite alternate var(--loop-state);
  }

  .gradient {
    width: 130%;
    height: 130%;
    opacity: 0.3;
    animation-duration: 24s;
  }

  .scene {
    min-width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: pixelated;
    opacity: 0.19;
  }

  .backdrop:is(.still, :global([inert])) :is(.scene, .gradient) {
    animation-play-state: paused;
  }

  @keyframes drift {
    to {
      transform: translate(calc(100vw - 100%), calc(100vh - 100%));
    }
  }
</style>
