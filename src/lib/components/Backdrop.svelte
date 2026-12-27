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
  const layer = $derived({
    ...requested,
    kind: design?.shader ?? requested.kind,
    mirror: design?.mirror,
    hue: design?.hue,
    speed: design?.speed,
    editing: preview.active && !!preview.draft,
  });
  const layers = new BackdropLayers(untrack(() => layer));
  const { kind, cover, scene, mirror, hue, speed } = $derived(layers.current);
  const clock = $derived({ kind, elapsed: 0 });

  $effect.pre(() => layers.show(layer, still));

  function mountCanvas(canvas: HTMLCanvasElement) {
    return untrack(() => {
      if (kind === "stars" && !detectGpu()) {
        canvas.classList.add("starlight");
        return drawStars(canvas);
      }
      return isShader(kind) ? drawShader(canvas, kind, clock) : undefined;
    });
  }
</script>

<div class="scenery" aria-hidden="true">
  {#key layers.key}
    <div
      class={["backdrop", kind, { still }]}
      style:--poster={isShader(kind) ? `url(${stillImage(kind, currentTheme())})` : undefined}
      style:--tint={hue ? `hue-rotate(${hue}deg)` : undefined}
      style:transform={mirror ? "scaleX(-1)" : undefined}
      onintroend={() => layers.finish()}
      transition:fade={{ duration: still ? 0 : 280, easing: sineInOut }}
    >
      {#if kind !== "cover" && kind !== "none"}
        <canvas
          data-still={still || undefined}
          data-speed={speed}
          data-hue={hue}
          {@attach mountCanvas}
        ></canvas>
      {:else if kind === "cover" && scene}
        <div class="landscape" style:--sky={scene.sky}>
          <img class="scene" src={scene.src} alt="">
        </div>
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

  /* Add the fading layers together inside this stack so the desktop never flashes through. */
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

  .gradient {
    position: absolute;
    top: 0;
    left: 0;
    width: 130%;
    height: 130%;
    opacity: 0.3;
    animation: drift 24s ease-in-out infinite alternate var(--loop-state);
  }

  .landscape {
    position: absolute;
    inset: 0;
    /* Shade the header here so switching folders doesn't repaint a full-window overlay. */
    background: linear-gradient(
      color-mix(in srgb, var(--sky) 4%, var(--background)),
      color-mix(in srgb, var(--sky) 8%, var(--background)) 180px,
      color-mix(in srgb, var(--sky) 30%, var(--background)) 78%,
      var(--background)
    );
  }

  .scene {
    position: absolute;
    bottom: 0;
    width: 100%;
    height: auto;
    image-rendering: pixelated;
    mask-image: linear-gradient(transparent, #0005 32%, #0007 60%, black 90%);
    /* Keep bright details below the toolbar in short, wide windows. */
    mask-size: 100% min(100%, 100vh - 340px);
    mask-position: bottom;
    mask-repeat: no-repeat;
    opacity: 0.62;
    animation: dusk 22s ease-in-out infinite alternate var(--loop-state);
  }

  @keyframes dusk {
    to {
      opacity: 0.5;
    }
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
