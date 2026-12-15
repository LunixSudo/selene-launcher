<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import { fade } from "svelte/transition";
  import {
    animationLoop,
    SHADER_BACKDROPS,
    type ShaderBackdrop,
    startShader,
  } from "#lib/backdrops.ts";
  import type { Backdrop } from "#lib/state/settings.svelte.ts";

  const STAR_COUNT = 170;
  /** Shooting stars come every few seconds, sometimes two or three together. */
  const SHOOTING_PAUSE_MS: [number, number] = [2500, 9000];
  const SHOOTING_SPEED: [number, number] = [220, 1300];
  const SHOOTING_GROUP_CHANCE = 0.25;
  /** Down and to the left, about 30 degrees below the horizon. */
  const SHOOTING_ANGLE = Math.PI * 0.83;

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

  const reduceMotion = new MediaQuery("(prefers-reduced-motion: reduce)");
  const staticFrame = $derived(still || reduceMotion.current);
  let canvas = $state<HTMLCanvasElement>();

  $effect(() => {
    if (!canvas) {
      return;
    }
    if (kind === "stars") {
      return drawStars(canvas, staticFrame);
    }
    if (isShader(kind)) {
      return startShader(canvas, kind, staticFrame) ?? undefined;
    }
  });

  function isShader(kind: string): kind is ShaderBackdrop {
    return SHADER_BACKDROPS.includes(kind as ShaderBackdrop);
  }

  interface ShootingStar {
    x: number;
    y: number;
    speed: number;
    angle: number;
    length: number;
  }

  function between([min, max]: [number, number]): number {
    return min + Math.random() * (max - min);
  }

  interface Star {
    x: number;
    y: number;
    size: number;
    phase: number;
    speed: number;
  }

  /** Twinkling stars with now and then a shooting one. Returns a function that stops it. */
  function drawStars(canvas: HTMLCanvasElement, still: boolean): () => void {
    const context = canvas.getContext("2d");
    if (!context) {
      return () => {};
    }
    const stars: Star[] = Array.from({ length: STAR_COUNT }, () => ({
      x: Math.random(),
      y: Math.random(),
      size: Math.random() ** 3 * 1.6 + 0.4,
      phase: Math.random() * Math.PI * 2,
      speed: Math.random() * 0.0012 + 0.0004,
    }));
    let shooting: ShootingStar[] = [];
    let nextShooting = performance.now() + between(SHOOTING_PAUSE_MS);
    let lastFrame = performance.now();
    let frame = 0;
    let color = "";
    let drawn = 0;

    const resize = () => {
      const ratio = Math.min(devicePixelRatio || 1, 1.5);
      canvas.width = canvas.clientWidth * ratio;
      canvas.height = canvas.clientHeight * ratio;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      // Resizing clears the canvas, and a still sky is not redrawn on its own.
      if (still) {
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(draw);
      }
    };
    const draw = (now: number) => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      // Reading styles every frame is costly; every 30th frame still follows a theme switch.
      if (still || drawn++ % 30 === 0) {
        color = getComputedStyle(canvas).color;
      }
      context.clearRect(0, 0, width, height);
      context.fillStyle = color;
      for (const star of stars) {
        context.globalAlpha = still
          ? 0.7
          : 0.35 + 0.65 * Math.abs(Math.sin(star.phase + now * star.speed));
        context.beginPath();
        context.arc(star.x * width, star.y * height, star.size, 0, Math.PI * 2);
        context.fill();
      }

      if (!still && now >= nextShooting) {
        const count = Math.random() < SHOOTING_GROUP_CHANCE ? 2 + Math.round(Math.random()) : 1;
        for (let i = 0; i < count; i++) {
          shooting.push(launchShootingStar(width, height));
        }
        nextShooting = now + between(SHOOTING_PAUSE_MS);
      }
      // A long pause, like a hidden window, should not make them jump ahead.
      const seconds = Math.min(now - lastFrame, 100) / 1000;
      lastFrame = now;
      context.lineWidth = 1.6;
      context.lineCap = "round";
      for (const star of shooting) {
        star.x += Math.cos(star.angle) * star.speed * seconds;
        star.y += Math.sin(star.angle) * star.speed * seconds;
        const tailX = star.x - Math.cos(star.angle) * star.length;
        const tailY = star.y - Math.sin(star.angle) * star.length;
        const trail = context.createLinearGradient(star.x, star.y, tailX, tailY);
        trail.addColorStop(0, color);
        trail.addColorStop(1, "transparent");
        context.globalAlpha = 1;
        context.strokeStyle = trail;
        context.beginPath();
        context.moveTo(star.x, star.y);
        context.lineTo(tailX, tailY);
        context.stroke();
      }
      shooting = shooting.filter((star) => star.x > -star.length && star.y < height + star.length);
      context.globalAlpha = 1;
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    const stop = still ? null : animationLoop(draw);

    return () => {
      cancelAnimationFrame(frame);
      stop?.();
      observer.disconnect();
    };
  }

  /** Starts just past the top or right edge, so it flies in instead of appearing. */
  function launchShootingStar(width: number, height: number): ShootingStar {
    const speed = between(SHOOTING_SPEED);
    const length = 60 + speed * 0.12;
    const angle = SHOOTING_ANGLE + (Math.random() - 0.5) * 0.2;
    const fromTop = Math.random() < width / (width + height);
    return {
      x: fromTop ? between([width * 0.25, width + length]) : width + length,
      y: fromTop ? -length : between([-length, height * 0.5]),
      speed,
      angle,
      length,
    };
  }
</script>

{#key kind}
  <div
    class="backdrop {kind}"
    class:still={staticFrame}
    aria-hidden="true"
    transition:fade={{ duration: reduceMotion.current ? 0 : 400 }}
  >
    {#if kind === "stars" || isShader(kind)}
      <canvas bind:this={canvas}></canvas>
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

  .stars {
    background:
      radial-gradient(
        circle at 85% 10%,
        color-mix(in srgb, var(--accent) 22%, transparent),
        transparent 45%
      ),
      radial-gradient(circle at 10% 90%, rgb(52 224 210 / 0.08), transparent 40%);
  }

  canvas {
    width: 100%;
    height: 100%;
    color: var(--text);
  }

  .aurora canvas {
    opacity: 0.5;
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
    opacity: 0.5;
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
