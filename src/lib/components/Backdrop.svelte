<script lang="ts">
  import { untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { drawShader, isShader, stillImage } from "#lib/backdrops.ts";
  import { detectGpu } from "#lib/gpu.ts";
  import { drawStars } from "#lib/stars.ts";
  import { type Backdrop, currentTheme } from "#lib/state/settings.svelte.ts";

  let {
    kind,
    still = false,
    cover = null,
    scene = null,
  }: {
    kind: Backdrop | "cover";
    still?: boolean;
    cover?: string | null;
    scene?: { src: string; focus: string } | null;
  } = $props();

  function mountCanvas(canvas: HTMLCanvasElement) {
    // Reversing a fade reuses the outgoing canvas. Only a new node needs a new context.
    return untrack(() => {
      if (kind === "stars" && !detectGpu()) {
        canvas.classList.add("starlight");
        return drawStars(canvas);
      }
      if (isShader(kind)) return drawShader(canvas, kind);
    });
  }
</script>

{#key kind}
  <div
    class={["backdrop", kind, { still }]}
    style:--poster={isShader(kind) ? `url(${stillImage(kind, currentTheme())})` : undefined}
    aria-hidden="true"
    transition:fade={{ duration: still ? 0 : 360 }}
  >
    {#if kind !== "cover" && kind !== "none"}
      <canvas data-still={still || undefined} {@attach mountCanvas}></canvas>
    {:else if kind === "cover" && scene}
      <span
        class="scene"
        style:background-image={`url("${scene.src}")`}
        style:background-position-y={scene.focus.split(" ")[1]}
      ></span>
    {:else if kind === "cover" && cover}
      <span class="cover" style:background-image={cover}></span>
    {/if}
  </div>
{/key}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
  }

  canvas {
    width: 100%;
    height: 100%;
    color: var(--text);
  }

  canvas:global(.starlight),
  .backdrop:has(> canvas:global([hidden])) {
    background: var(--background) var(--poster) center / cover no-repeat;
  }

  .cover {
    position: absolute;
    inset: 0;
    background-size: 220% 220%;
    opacity: 0.55;
    animation: flow 24s ease-in-out infinite alternate;
  }

  /* The scene drifts slowly along its width, which the window shows only part of. */
  .scene {
    position: absolute;
    inset: 0;
    background-size: cover;
    image-rendering: pixelated;
    opacity: 0.34;
    animation: drift 90s ease-in-out infinite alternate;
  }

  .still .scene,
  .still .cover {
    animation-play-state: paused;
  }

  @keyframes drift {
    from {
      background-position-x: 0%;
    }
    to {
      background-position-x: 100%;
    }
  }

  @keyframes flow {
    from {
      background-position: 0% 0%;
    }
    to {
      background-position: 100% 100%;
    }
  }
</style>
