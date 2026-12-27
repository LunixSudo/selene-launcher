import { ACCENTS } from "./accents.ts";
import aurora from "./backdrops/aurora.glsl?raw";
import bokeh from "./backdrops/bokeh.glsl?raw";
import common from "./backdrops/common.glsl?raw";
import dunes from "./backdrops/dunes.glsl?raw";
import eclipse from "./backdrops/eclipse.glsl?raw";
import halo from "./backdrops/halo.glsl?raw";
import liquid from "./backdrops/liquid.glsl?raw";
import { bindNoise } from "./backdrops/noise.ts";
import peaks from "./backdrops/peaks.glsl?raw";
import { BackdropPacing, backdropSize } from "./backdrops/quality.ts";
import rays from "./backdrops/rays.glsl?raw";
import sky from "./backdrops/sky.glsl?raw";
import stars from "./backdrops/stars.glsl?raw";
import tide from "./backdrops/tide.glsl?raw";
import waves from "./backdrops/waves.glsl?raw";
import { nextFrameTime } from "./frame-timing.ts";
import { detectGpu } from "./gpu";

const landscapes = { aurora, stars, eclipse, peaks, tide, dunes };
const effects = { halo, rays, liquid, bokeh, waves };
const fragments = { ...landscapes, ...effects };
export type ShaderBackdrop = keyof typeof fragments;
export const SHADER_BACKDROPS = Object.keys(fragments) as ShaderBackdrop[];

export function isShader(kind: string): kind is ShaderBackdrop {
  return Object.hasOwn(fragments, kind);
}

export const GALLERY_TIME = 40;

interface SceneClock {
  elapsed: number;
}

/** Keep the still frame up to date without animating an idle window. */
export function watchBackdrop(
  canvas: HTMLCanvasElement,
  resize: (detail: number | "still") => void,
  draw: (elapsed: number, restyle: boolean) => void,
  clock: SceneClock = { elapsed: 0 },
): () => void {
  const pacing = new BackdropPacing(detectGpu());
  const layer = canvas.parentElement;
  let outgoing = false;
  let frame = 0;
  let nextDraw = 0;
  let previousTick = 0;
  let resized = true;
  let still = canvas.hasAttribute("data-still");
  let playing = !still && !document.hidden && document.hasFocus();
  let visible = true;
  let speed = Number(canvas.dataset?.speed ?? 100) / 100;
  let elapsed = clock.elapsed;
  let restyle = true;

  const tick = (now: number) => {
    frame = playing ? requestAnimationFrame(tick) : 0;
    const interval = previousTick ? now - previousTick : 0;
    previousTick = now;
    if (playing) {
      elapsed += Math.min(interval, 1.5 * pacing.interval) * speed;
      const detail = pacing.detail;
      pacing.sample(interval);
      if (detail !== pacing.detail) resized = true;
    }
    const next = nextFrameTime(now, resized ? 0 : nextDraw, pacing.interval);
    if (next === null) return;
    if (resized) {
      resize(still ? "still" : pacing.detail);
      resized = false;
    }
    nextDraw = next;
    clock.elapsed = elapsed;
    draw(elapsed, restyle);
    restyle = false;
  };

  const redraw = () => {
    nextDraw = 0;
    if (!frame && visible && !outgoing && !document.hidden) frame = requestAnimationFrame(tick);
  };
  const sync = () => {
    playing = !still && visible && !document.hidden && document.hasFocus();
    previousTick = 0;
    pacing.resetSample();
    cancelAnimationFrame(frame);
    frame = 0;
    if (playing || !nextDraw) redraw();
  };

  // Fade out the last frame so we only render one scene at a time. Reuse this canvas if the player
  // switches back mid-fade.
  const freeze = () => {
    outgoing = true;
    cancelAnimationFrame(frame);
    frame = 0;
  };
  const resume = () => {
    if (!outgoing) return;
    outgoing = false;
    sync();
  };
  layer?.addEventListener("outrostart", freeze);
  layer?.addEventListener("introstart", resume);

  // Resize and draw in the same frame. Changing the buffer size clears the canvas.
  const queueResize = () => {
    resized = true;
    redraw();
  };
  const size = new ResizeObserver(queueResize);
  size.observe(canvas);
  const visibility = new IntersectionObserver((entries) => {
    const entry = entries.at(-1);
    if (!entry || visible === entry.isIntersecting) return;
    visible = entry.isIntersecting;
    sync();
  });
  visibility.observe(canvas);
  addEventListener("resize", queueResize);
  const appearance = new MutationObserver(() => {
    speed = Number(canvas.dataset?.speed ?? 100) / 100;
    const paused = canvas.hasAttribute("data-still");
    if (paused !== still) {
      still = paused;
      resized = true;
      sync();
    }
    restyle = true;
    redraw();
  });
  appearance.observe(canvas, { attributeFilter: ["data-still", "data-speed", "data-hue"] });
  appearance.observe(document.documentElement, {
    attributeFilter: ["data-theme", "data-style", "style"],
  });
  addEventListener("focus", sync);
  addEventListener("blur", sync);
  document.addEventListener("visibilitychange", sync);

  return () => {
    freeze();
    layer?.removeEventListener("outrostart", freeze);
    layer?.removeEventListener("introstart", resume);
    size.disconnect();
    visibility.disconnect();
    removeEventListener("resize", queueResize);
    appearance.disconnect();
    removeEventListener("focus", sync);
    removeEventListener("blur", sync);
    document.removeEventListener("visibilitychange", sync);
  };
}

const VERTEX = `
attribute vec2 position;
void main() {
  gl_Position = vec4(position, 0.0, 1.0);
}
`;

function compile(gl: WebGLRenderingContext, type: number, source: string): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) {
    return null;
  }
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  return gl.getShaderParameter(shader, gl.COMPILE_STATUS) ? shader : null;
}

interface Palette {
  accent: string;
  light: boolean;
  hue: number;
}

// Match the gallery's CSS hue-rotate() in one shader pass, even at full resolution.
export function hueRotation(degrees: number) {
  const radians = (degrees * Math.PI) / 180;
  const c = Math.cos(radians);
  const s = Math.sin(radians);
  const d = 1 - c;
  return [
    0.213 * (d - s) + c,
    0.213 * d + 0.143 * s,
    0.213 * d - 0.787 * s,
    0.715 * (d - s),
    0.715 * d + c + 0.14 * s,
    0.715 * (d + s),
    0.072 * d + 0.928 * s,
    0.072 * d - 0.283 * s,
    0.072 * (d + s) + c,
  ];
}

function accentColor(value: string): [number, number, number] {
  const hex = /^#([0-9a-f]{6})$/i.exec(value)?.[1] ?? ACCENTS.violet.slice(1);
  const channel = (at: number) => Number.parseInt(hex.slice(at, at + 2), 16) / 255;
  return [channel(0), channel(2), channel(4)];
}

/** Background color behind the canvas. Use all zeros when the window shows through. */
function pageColor(canvas: HTMLCanvasElement): [number, number, number, number] {
  if (!canvas.isConnected) {
    return [0, 0, 0, 0];
  }
  const [red, green, blue, alpha = 1] =
    getComputedStyle(document.body)
      .backgroundColor.match(/[\d.]+/g)
      ?.map(Number) ?? [];
  if (red === undefined || green === undefined || blue === undefined || alpha < 1) {
    return [0, 0, 0, 0];
  }
  return [red / 255, green / 255, blue / 255, 1];
}

function isLight(theme: string | undefined): boolean {
  return (
    theme === "light" || (theme !== "dark" && matchMedia("(prefers-color-scheme: light)").matches)
  );
}

function contextFor(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext("webgl", { antialias: false, preserveDrawingBuffer: false });
  if (!gl) return null;
  if (bindNoise(gl)) return gl;
  gl.getExtension("WEBGL_lose_context")?.loseContext();
  return null;
}

function createRenderer(gl: WebGLRenderingContext, kind: ShaderBackdrop) {
  const canvas = gl.canvas as HTMLCanvasElement;
  const source = `${common}\n${sky}\n${fragments[kind]}`;
  const vertex = compile(gl, gl.VERTEX_SHADER, VERTEX);
  const fragment = compile(gl, gl.FRAGMENT_SHADER, source);
  const program = gl.createProgram();
  if (!vertex || !fragment || !program) return null;
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.deleteShader(vertex);
  gl.deleteShader(fragment);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    return null;
  }
  gl.useProgram(program);

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const position = gl.getAttribLocation(program, "position");
  gl.enableVertexAttribArray(position);
  gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);

  const resolution = gl.getUniformLocation(program, "u_resolution");
  const time = gl.getUniformLocation(program, "u_time");
  const accent = gl.getUniformLocation(program, "u_accent");
  const light = gl.getUniformLocation(program, "u_light");
  const background = gl.getUniformLocation(program, "u_background");
  const hue = gl.getUniformLocation(program, "u_hue");

  return (seconds: number, palette?: Palette) => {
    if (palette) {
      gl.uniform3fv(accent, accentColor(palette.accent));
      gl.uniform1f(light, palette.light ? 1 : 0);
      gl.uniform4fv(background, pageColor(canvas));
      gl.uniformMatrix3fv(hue, false, hueRotation(palette.hue));
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(resolution, canvas.width, canvas.height);
    gl.uniform1f(time, seconds);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

export function drawShader(
  canvas: HTMLCanvasElement,
  kind: ShaderBackdrop,
  clock: SceneClock = { elapsed: 0 },
) {
  let stop: (() => void) | null = null;
  const start = () => {
    canvas.hidden = false;
    stop = startShader(canvas, kind, clock);
    canvas.hidden = !stop;
  };
  const lost = (event: Event) => {
    event.preventDefault();
    canvas.hidden = true;
    stop?.();
    stop = null;
  };

  canvas.addEventListener("webglcontextlost", lost);
  canvas.addEventListener("webglcontextrestored", start);
  start();
  return () => {
    canvas.removeEventListener("webglcontextlost", lost);
    canvas.removeEventListener("webglcontextrestored", start);
    stop?.();
  };
}

export function createScene(canvas: HTMLCanvasElement, kind: ShaderBackdrop) {
  const gl = contextFor(canvas);
  if (!gl) return null;
  const dispose = () => {
    if (!gl.isContextLost()) gl.getExtension("WEBGL_lose_context")?.loseContext();
  };
  const paint = createRenderer(gl, kind);
  if (!paint) {
    dispose();
    return null;
  }
  return { paint, dispose };
}

function startShader(canvas: HTMLCanvasElement, kind: ShaderBackdrop, clock: SceneClock) {
  const scene = createScene(canvas, kind);
  if (!scene) return null;
  const gpu = detectGpu();
  const resize = (detail: number | "still") => {
    const { width, height } = backdropSize(
      canvas.clientWidth,
      canvas.clientHeight,
      window.devicePixelRatio,
      gpu,
      detail,
    );
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
  };

  const paint = (elapsed: number, restyle: boolean) => {
    const root = document.documentElement;
    const palette = restyle
      ? {
          accent: getComputedStyle(root).getPropertyValue("--accent").trim(),
          light: isLight(root.dataset.theme),
          hue: Number(canvas.dataset.hue ?? 0),
        }
      : undefined;
    scene.paint(GALLERY_TIME + elapsed / 1000, palette);
  };
  const stop = watchBackdrop(canvas, resize, paint, clock);
  return () => {
    stop();
    scene.dispose();
  };
}

export function stillImage(kind: ShaderBackdrop, theme: string): string {
  const suffix = isLight(theme) ? "-light" : "";
  return `/backdrops/${kind}${suffix}.webp`;
}

export function previewImage(kind: ShaderBackdrop, accent: string, theme: string): string {
  const folder = Object.hasOwn(effects, kind) ? `${accent}/` : "";
  const suffix = isLight(theme) ? "-light" : "";
  return `/backdrops/previews/${folder}${kind}${suffix}.webp`;
}
