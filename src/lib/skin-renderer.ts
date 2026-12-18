import {
  FlyingAnimation,
  IdleAnimation,
  RunningAnimation,
  SkinViewer,
  WalkingAnimation,
  WaveAnimation,
} from "skinview3d";
import type { SkinVariant } from "./api.ts";
import { MAX_FPS, nextFrameTime } from "./frame-timing.ts";
import type { SkinAnimation } from "./state/settings.svelte.ts";

const IDLE_MS = 1000 / 30;
const INTERACTIVE_MS = 1000 / MAX_FPS;
const BOUNCE_MS = 420;
const DEFAULT_ZOOM = 0.8;
const FLIGHT_ZOOM_PER_ASPECT = 0.53;
// Sample each pose once when the system requests reduced motion.
const stillAt = { idle: 0, walk: 0.2, run: 0.1, fly: 3.5, wave: 0.5 };
const poses = {
  idle: IdleAnimation,
  walk: WalkingAnimation,
  run: RunningAnimation,
  fly: FlyingAnimation,
  wave: WaveAnimation,
};

function hasBinaryAlpha(canvas: HTMLCanvasElement): boolean {
  const { width, height } = canvas;
  // Avoid reading large HD textures back from the GPU. They keep the normal blending path.
  if (width * height > 128 * 128) return false;
  const context = canvas.getContext("2d");
  if (!context) return false;
  let pixels: ImageData;
  try {
    pixels = context.getImageData(0, 0, width, height);
  } catch {
    // The preview can still use the standard blending path when pixel reads are blocked.
    return false;
  }
  const { data } = pixels;
  for (let i = 3; i < data.length; i += 4) {
    if (data[i] !== 0 && data[i] !== 255) return false;
  }
  return true;
}

export class SkinRenderer {
  private readonly viewer: SkinViewer;
  private frame: number | null = null;
  private previous: number | null = null;
  private next = 0;
  private nextIdle = 0;
  private turning = false;
  private bounceAt: number | null = null;
  private prepared = false;
  private playing = false;
  private lost = false;
  private poseName: SkinAnimation = "idle";
  private hasCape = false;
  private solidSkin = false;
  private solidCape = true;
  private onPaint?: () => void;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private width: number,
    private height: number,
  ) {
    const viewer = new SkinViewer({
      canvas,
      width,
      height,
      pixelRatio: 1.5,
      renderPaused: true,
      zoom: DEFAULT_ZOOM,
    });
    this.viewer = viewer;
    // Downsample the small canvas instead of running a separate FXAA shader.
    // Match the linear colour output of the original intermediate render target.
    viewer.fxaaPass.enabled = false;
    viewer.renderer.outputColorSpace = "srgb-linear";
    viewer.controls.enableZoom = false;
    viewer.controls.enablePan = false;
    viewer.controls.dampingFactor = 0.3;
    viewer.controls.addEventListener("change", this.rotate);
    viewer.playerWrapper.rotation.y = -0.45;
    canvas.addEventListener("webglcontextlost", this.suspend);
    canvas.addEventListener("webglcontextrestored", this.restore);
  }

  resize(width: number, height: number) {
    if (!width || !height || (this.width === width && this.height === height)) return;
    this.width = width;
    this.height = height;
    this.viewer.setSize(width, height);
    this.fitPose();
    this.request();
  }

  skin(image: HTMLImageElement, variant: SkinVariant | undefined, onPaint: () => void) {
    const model = variant === "classic" ? "default" : (variant ?? "auto-detect");
    this.viewer.loadSkin(image, { model });
    this.solidSkin = hasBinaryAlpha(this.viewer.skinCanvas);
    this.updateBlending();
    this.prepared = true;
    this.onPaint = onPaint;
    this.request();
  }

  cape(image: HTMLImageElement | null) {
    if (image) {
      this.viewer.loadCape(image, { backEquipment: this.equipment });
    } else {
      if (!this.hasCape) return;
      this.viewer.resetCape();
    }
    this.hasCape = image !== null;
    this.solidCape = !image || hasBinaryAlpha(this.viewer.capeCanvas);
    this.updateBlending();
    this.fitPose();
    this.request();
  }

  pose(name: SkinAnimation, still: boolean) {
    const animation = new poses[name]();
    if (name === "walk") animation.speed = 0.6;
    this.viewer.animation = animation;
    this.viewer.controls.enableDamping = !still;
    this.poseName = name;
    if (this.hasCape) this.viewer.playerObject.backEquipment = this.equipment;
    if (still) {
      animation.progress = stillAt[name];
      animation.update(this.viewer.playerObject, 0);
    }
    this.fitPose();
    this.request();
  }

  private updateBlending() {
    // Cutout textures need only one pass. Translucent pixels need the back faces drawn first.
    const single = this.solidSkin && this.solidCape;
    this.viewer.playerObject.traverse((part) => {
      if (!("material" in part)) return;
      const { material } = part;
      if (material && typeof material === "object" && "forceSinglePass" in material) {
        material.forceSinglePass = single;
      }
    });
  }

  private get equipment() {
    return this.poseName === "fly" ? "elytra" : "cape";
  }

  private fitPose() {
    // skinview3d frames by height. Leave room for the widest side view on tall canvases.
    const aspect = this.width / this.height;
    let target = DEFAULT_ZOOM;
    if (this.poseName === "fly") {
      // Framing must stay fixed while the pointer moves between cape previews.
      target = Math.min(DEFAULT_ZOOM, aspect * FLIGHT_ZOOM_PER_ASPECT);
    } else if (this.poseName === "run" || this.poseName === "wave") {
      const withCape = this.poseName === "run" && this.hasCape;
      target = Math.min(DEFAULT_ZOOM, aspect * (withCape ? 0.8 : 1));
    }
    if (this.viewer.zoom !== target) this.viewer.zoom = target;
  }

  play(enabled: boolean) {
    if (this.playing === enabled) return;
    this.playing = enabled;
    if (enabled) this.request();
    else {
      this.resetTiming();
      if (this.bounceAt !== null) this.bounce(1);
    }
  }

  hop() {
    if (this.playing) this.bounceAt = performance.now();
  }

  private bounce(progress: number) {
    const height = Math.sin(progress * Math.PI);
    const wave = height * (1 - progress);
    const player = this.viewer.playerWrapper;
    player.scale.set(1 + wave * 0.12, 1 - wave * 0.1, 1 + wave * 0.12);
    player.position.y = height * 3;
    if (progress === 1) this.bounceAt = null;
  }

  private rotate = () => {
    if (this.playing) this.turning = true;
    else this.request();
  };

  private suspend = () => {
    this.lost = true;
    this.cancel();
  };

  private restore = () => {
    this.lost = false;
    this.resetTiming();
    this.request();
  };

  private resetTiming() {
    this.previous = null;
    this.next = 0;
    this.nextIdle = 0;
    this.turning = false;
  }

  // Skin, pose, cape and size often arrive together. Paint them in a single frame.
  private request() {
    if (this.prepared && !this.lost && this.frame === null) {
      this.frame = requestAnimationFrame(this.draw);
    }
  }

  private draw = (now: number) => {
    this.frame = null;
    if (this.playing) {
      this.request();
      // Dragging and the short settling motion shouldn't wait for the next idle pose.
      const next = nextFrameTime(now, this.next, INTERACTIVE_MS);
      if (next === null) return;
      const idle = nextFrameTime(now, this.nextIdle, IDLE_MS);
      if (idle === null && !this.turning && this.bounceAt === null) return;
      this.next = next;
      if (idle !== null) this.nextIdle = idle;
      const elapsed = Math.min(now - (this.previous ?? now), 100);
      this.previous = now;
      this.viewer.animation?.update(this.viewer.playerObject, elapsed / 1000);
      if (this.bounceAt !== null) {
        this.bounce(Math.min(1, Math.max(0, now - this.bounceAt) / BOUNCE_MS));
      }
      if (this.turning) this.turning = this.viewer.controls.update();
    }
    this.viewer.render();
    this.onPaint?.();
    this.onPaint = undefined;
  };

  private cancel() {
    if (this.frame !== null) cancelAnimationFrame(this.frame);
    this.frame = null;
  }

  dispose() {
    this.cancel();
    this.canvas.removeEventListener("webglcontextlost", this.suspend);
    this.canvas.removeEventListener("webglcontextrestored", this.restore);
    this.viewer.controls.removeEventListener("change", this.rotate);
    this.viewer.dispose();
    // Otherwise repeated visits can evict the live background's WebGL context.
    this.viewer.renderer.forceContextLoss();
  }
}
