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
import { detectGpu } from "./gpu";

const landscapes = { aurora, stars, eclipse, peaks, tide, dunes };
const effects = { halo, rays, liquid, bokeh, waves };
const fragments = { ...landscapes, ...effects };
export type ShaderBackdrop = keyof typeof fragments;
export const SHADER_BACKDROPS = Object.keys(fragments) as ShaderBackdrop[];

export function isShader(kind: string): kind is ShaderBackdrop {
  return Object.hasOwn(fragments, kind);
}

const GALLERY_TIME = 40;

/** Keep a still frame current without running an animation while the window is idle. */
export function watchBackdrop(
  canvas: HTMLCanvasElement,
  resize: (detail: number | "still") => void,
  draw: (elapsed: number, restyle: boolean) => void,
): () => void {
  const pacing = new BackdropPacing(detectGpu()?.weak ?? false);
  let frame = 0;
  let lastDraw = 0;
  let previousTick = 0;
  let resized = true;
  let still = canvas.hasAttribute("data-still");
  let playing = !still && !document.hidden && document.hasFocus();
  let elapsed = 0;
  let restyle = true;

  const tick = (now: number) => {
    frame = playing ? requestAnimationFrame(tick) : 0;
    const interval = previousTick ? now - previousTick : 0;
    previousTick = now;
    if (playing) {
      elapsed += Math.min(interval, 160);
      const detail = pacing.detail;
      pacing.sample(interval);
      if (detail !== pacing.detail) resized = true;
    }
    if (resized || !lastDraw || now - lastDraw >= pacing.interval - 1) {
      if (resized) {
        resize(still ? "still" : pacing.detail);
        resized = false;
      }
      lastDraw = now;
      draw(elapsed, restyle);
      restyle = false;
    }
  };

  const redraw = () => {
    lastDraw = 0;
    if (!frame && !document.hidden) frame = requestAnimationFrame(tick);
  };
  const sync = () => {
    playing = !still && !document.hidden && document.hasFocus();
    previousTick = 0;
    pacing.resetSample();
    cancelAnimationFrame(frame);
    frame = 0;
    if (playing || !lastDraw) redraw();
  };

  // Resize and paint together: changing the drawing buffer clears the previous frame.
  const queueResize = () => {
    resized = true;
    redraw();
  };
  const size = new ResizeObserver(queueResize);
  size.observe(canvas);
  addEventListener("resize", queueResize);
  const appearance = new MutationObserver(() => {
    const paused = canvas.hasAttribute("data-still");
    if (paused !== still) {
      still = paused;
      resized = true;
      sync();
    }
    restyle = true;
    redraw();
  });
  appearance.observe(canvas, { attributeFilter: ["data-still"] });
  appearance.observe(document.documentElement, {
    attributeFilter: ["data-theme", "data-style", "style"],
  });
  addEventListener("focus", sync);
  addEventListener("blur", sync);
  document.addEventListener("visibilitychange", sync);

  return () => {
    cancelAnimationFrame(frame);
    size.disconnect();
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
}

function accentColor(value: string): [number, number, number] {
  const hex = /^#([0-9a-f]{6})$/i.exec(value)?.[1] ?? "6b5bff";
  return [0, 2, 4].map((at) => Number.parseInt(hex.slice(at, at + 2), 16) / 255) as [
    number,
    number,
    number,
  ];
}

/** The solid colour behind the canvas, or all zeros when the window itself shows through. */
function pageColor(canvas: HTMLCanvasElement): [number, number, number, number] {
  if (!canvas.isConnected) {
    return [0, 0, 0, 0];
  }
  const channels = getComputedStyle(document.body)
    .backgroundColor.match(/[\d.]+/g)
    ?.map(Number);
  if (!channels || channels.length < 3 || (channels[3] ?? 1) < 1) {
    return [0, 0, 0, 0];
  }
  return [channels[0] / 255, channels[1] / 255, channels[2] / 255, 1];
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
  const prelude = Object.hasOwn(landscapes, kind) ? sky : "";
  const source = `${common}\n${prelude}\n${fragments[kind]}`;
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

  return (seconds: number, palette?: Palette) => {
    if (palette) {
      gl.uniform3fv(accent, accentColor(palette.accent));
      gl.uniform1f(light, palette.light ? 1 : 0);
      gl.uniform4fv(background, pageColor(canvas));
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(resolution, canvas.width, canvas.height);
    gl.uniform1f(time, seconds);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

export function drawShader(canvas: HTMLCanvasElement, kind: ShaderBackdrop) {
  let stop: (() => void) | null = null;
  const start = () => {
    canvas.hidden = false;
    stop = startShader(canvas, kind);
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

function startShader(canvas: HTMLCanvasElement, kind: ShaderBackdrop): (() => void) | null {
  const gl = contextFor(canvas);
  if (!gl) return null;
  const draw = createRenderer(gl, kind);
  if (!draw) {
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return null;
  }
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

  const stop = watchBackdrop(canvas, resize, (elapsed, restyle) => {
    const root = document.documentElement;
    const palette = restyle
      ? {
          accent: getComputedStyle(root).getPropertyValue("--accent").trim(),
          light: isLight(root.dataset.theme),
        }
      : undefined;
    draw(GALLERY_TIME + elapsed / 1000, palette);
  });
  return () => {
    stop();
    if (!gl.isContextLost()) gl.getExtension("WEBGL_lose_context")?.loseContext();
  };
}

export function stillImage(kind: ShaderBackdrop, theme: string): string {
  const suffix = isLight(theme) ? "-light" : "";
  return `/backdrops/${kind}${suffix}.webp`;
}

const previews = new Map<string, Map<string, string>>();

/** Landscapes use fixed pigments. Only the five effects pick up a custom accent. */
export function previewImage(kind: ShaderBackdrop, accent: string, theme: string): string {
  if (Object.hasOwn(landscapes, kind)) return stillImage(kind, theme);

  const light = isLight(theme);
  const key = `${accent} ${light}`;
  let frames = previews.get(key);
  if (!frames) {
    frames = renderEffects({ accent, light });
    if (frames.size) previews.set(key, frames);
  }
  return frames.get(kind) ?? stillImage(kind, theme);
}

// A single, short-lived context for the entire strip, separate from the live wallpaper.
function renderEffects(palette: Palette): Map<string, string> {
  const frames = new Map<string, string>();
  const canvas = document.createElement("canvas");
  canvas.width = 224;
  canvas.height = 138;
  const gl = contextFor(canvas);
  if (!gl) return frames;
  for (const kind of Object.keys(effects) as (keyof typeof effects)[]) {
    const draw = createRenderer(gl, kind);
    if (!draw || gl.isContextLost()) break;
    draw(GALLERY_TIME, palette);
    frames.set(kind, canvas.toDataURL());
  }
  gl.getExtension("WEBGL_lose_context")?.loseContext();
  return frames;
}
