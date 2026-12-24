<script lang="ts">
  import { watchTexture } from "#lib/skin-texture.ts";

  /** Draws one rectangle of a texture, plus an optional overlay from elsewhere in it. */
  let {
    src,
    x,
    y,
    width,
    height,
    overlay,
    reveal = false,
    onload,
    onerror,
  }: {
    src: string;
    x: number;
    y: number;
    width: number;
    height: number;
    overlay?: [number, number];
    reveal?: boolean;
    onload?: () => void;
    onerror?: () => void;
  } = $props();

  let canvas: HTMLCanvasElement;
  let painted = $state<string>();

  $effect(() => {
    const context = canvas.getContext("2d");
    if (!context) return;
    const [source, sx, sy, w, h, layer] = [src, x, y, width, height, overlay] as const;
    context.clearRect(0, 0, w, h);
    return watchTexture(
      source,
      (image) => {
        context.drawImage(image, sx, sy, w, h, 0, 0, w, h);
        if (layer) context.drawImage(image, layer[0], layer[1], w, h, 0, 0, w, h);
        if (reveal) painted = source;
        onload?.();
      },
      onerror,
    );
  });
</script>

<canvas
  bind:this={canvas}
  {width}
  {height}
  class={{ revealed: reveal && painted === src }}
  aria-hidden="true"
></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
  }

  :global(:root[data-motion="on"]) .revealed {
    animation: reveal-texture 180ms var(--ease);
  }

  @keyframes reveal-texture {
    from {
      opacity: 0;
    }
  }
</style>
