<script lang="ts">
  import { loadTexture } from "#lib/skin-texture.ts";

  /** Draws one rectangle of a texture, plus an optional overlay from elsewhere in it. */
  let {
    src,
    x,
    y,
    width,
    height,
    overlay,
    onerror,
  }: {
    src: string;
    x: number;
    y: number;
    width: number;
    height: number;
    overlay?: [number, number];
    onerror?: () => void;
  } = $props();

  let canvas: HTMLCanvasElement;

  $effect(() => {
    let active = true;
    const context = canvas.getContext("2d");
    if (!context) return;
    const [sx, sy, w, h, layer] = [x, y, width, height, overlay] as const;
    context.clearRect(0, 0, w, h);
    void loadTexture(src)
      .then((image) => {
        if (!active) return;
        context.drawImage(image, sx, sy, w, h, 0, 0, w, h);
        if (layer) context.drawImage(image, layer[0], layer[1], w, h, 0, 0, w, h);
      })
      .catch(() => {
        if (active) onerror?.();
      });
    return () => {
      active = false;
    };
  });
</script>

<canvas bind:this={canvas} {width} {height} aria-hidden="true"></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
  }
</style>
