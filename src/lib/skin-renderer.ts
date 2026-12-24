import { SkinViewer } from "skinview3d";
import type { SkinVariant } from "./api.ts";
import { MAX_FPS, nextFrameTime } from "./frame-timing.ts";
import { EquipmentLayer } from "./skin-equipment.ts";
import { SkinFraming } from "./skin-framing.ts";
import { SkinMotion } from "./skin-motion.ts";
import type { SkinAnimation } from "./state/settings.svelte.ts";

const IDLE_MS = 1000 / 30;
const INTERACTIVE_MS = 1000 / MAX_FPS;
const BOUNCE_MS = 420;
const TURN_STEP = Math.PI / 4;
const TURN_DECAY_MS = 50;
const DEFAULT_ZOOM = 0.8;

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
  private readonly motion: SkinMotion;
  private readonly framing: SkinFraming;
  private frame: number | null = null;
  private previous: number | null = null;
  private next = 0;
  private nextIdle = 0;
  private turning = false;
  private targetYaw = -0.45;
  private bounceAt: number | null = null;
  private prepared = false;
  private playing = false;
  private lost = false;
  private poseName: SkinAnimation = "idle";
  private readonly cloak: EquipmentLayer;
  private readonly wings: EquipmentLayer;
  private capeTexture: HTMLImageElement | null = null;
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
    this.motion = new SkinMotion(viewer.playerObject);
    this.cloak = new EquipmentLayer(viewer.playerObject.cape);
    this.wings = new EquipmentLayer(viewer.playerObject.elytra);
    this.framing = new SkinFraming(viewer, this.wings);
    // Downsample the small canvas instead of running a separate FXAA shader.
    // Match the linear colour output of the original intermediate render target.
    viewer.fxaaPass.enabled = false;
    viewer.renderer.outputColorSpace = "srgb-linear";
    viewer.controls.enableZoom = false;
    viewer.controls.enablePan = false;
    viewer.controls.dampingFactor = 0.3;
    viewer.controls.addEventListener("change", this.rotate);
    viewer.playerWrapper.rotation.y = this.targetYaw;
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
    if (!image && !this.hasCape) return;
    if (image && image !== this.capeTexture) {
      this.viewer.loadCape(image, { makeVisible: false });
      this.capeTexture = image;
      this.solidCape = hasBinaryAlpha(this.viewer.capeCanvas);
      this.updateBlending();
    }
    this.hasCape = !!image;
    this.showEquipment(this.playing);
    this.fitPose();
    this.request();
  }

  private showEquipment(animate: boolean) {
    const flying = this.poseName === "fly";
    this.cloak.show(this.hasCape && !flying, animate);
    this.wings.show(this.hasCape && flying, animate);
    if (!animate) this.releaseCape();
  }

  private releaseCape() {
    if (this.hasCape || !this.capeTexture || this.cloak.changing || this.wings.changing) return;
    this.viewer.resetCape();
    this.capeTexture = null;
    this.solidCape = true;
    this.updateBlending();
  }

  pose(name: SkinAnimation, still: boolean) {
    this.motion.pose(name, still, this.playing);
    this.viewer.controls.enableDamping = !still;
    this.poseName = name;
    this.showEquipment(this.playing && !still);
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

  private fitPose() {
    // skinview3d frames by height. Leave room for the widest side view on tall canvases.
    const aspect = this.width / this.height;
    this.motion.fitFlight(aspect);
    let target = DEFAULT_ZOOM;
    if (this.poseName === "run" || this.poseName === "wave") {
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
      if (this.cloak.changing || this.wings.changing) {
        this.showEquipment(false);
        this.request();
      }
      this.viewer.playerWrapper.rotation.y = this.targetYaw;
      if (this.bounceAt !== null) this.bounce(1);
    }
  }

  hop() {
    if (this.playing) this.bounceAt = performance.now();
  }

  turn(direction: -1 | 1) {
    this.targetYaw += direction * TURN_STEP;
    if (!this.playing) this.viewer.playerWrapper.rotation.y = this.targetYaw;
    this.request();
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
    const flying = this.poseName === "fly";
    let poseLimit: number | undefined;
    let elapsed = null;
    if (this.playing) {
      this.request();
      // Dragging and the short settling motion shouldn't wait for the next idle pose.
      const next = nextFrameTime(now, this.next, INTERACTIVE_MS);
      if (next === null) return;
      const idle = nextFrameTime(now, this.nextIdle, IDLE_MS);
      const { rotation } = this.viewer.playerWrapper;
      const delta = this.targetYaw - rotation.y;
      if (
        idle === null &&
        !this.motion.changing &&
        !this.cloak.changing &&
        !this.wings.changing &&
        !this.turning &&
        !delta &&
        this.bounceAt === null
      )
        return;
      this.next = next;
      if (idle !== null) this.nextIdle = idle;
      elapsed = Math.min(now - (this.previous ?? now), 100);
      this.previous = now;
      if (delta) {
        const remaining = delta * Math.exp(-elapsed / TURN_DECAY_MS);
        rotation.y = Math.abs(remaining) < 0.001 ? this.targetYaw : this.targetYaw - remaining;
      }
      poseLimit = this.motion.advance(
        elapsed / 1000,
        flying ? this.framing.flightLimit : undefined,
      );
      if (this.bounceAt !== null) {
        this.bounce(Math.min(1, Math.max(0, now - this.bounceAt) / BOUNCE_MS));
      }
      if (this.turning) this.turning = this.viewer.controls.update();
    }
    if (this.cloak.changing || this.wings.changing) {
      this.cloak.advance(elapsed);
      this.wings.advance(elapsed);
      this.releaseCape();
    }
    this.framing.update(flying, elapsed, poseLimit);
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
