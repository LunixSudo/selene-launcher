import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { SkinRenderer } from "./skin-renderer.ts";

const layer = { forceSinglePass: false };
function canvasWithAlpha(alpha: number) {
  const data = new Uint8ClampedArray([0, 0, 0, 0, 10, 20, 30, alpha]);
  return { width: 2, height: 1, getContext: () => ({ getImageData: () => ({ data }) }) };
}

const viewer = vi.hoisted(() => ({
  setZoom: vi.fn(),
  updatePose: vi.fn(),
  controls: { addEventListener: vi.fn(), removeEventListener: vi.fn(), update: vi.fn() },
  playerWrapper: { rotation: { y: 0 }, position: { y: 0 }, scale: { set: vi.fn() } },
  playerObject: { backEquipment: null as string | null, traverse: vi.fn() },
  get skinCanvas() {
    return canvasWithAlpha(255);
  },
  get capeCanvas() {
    return canvasWithAlpha(255);
  },
  loadSkin: vi.fn(),
  loadCape: vi.fn(),
  resetCape: vi.fn(),
  setSize: vi.fn(),
  render: vi.fn(),
  dispose: vi.fn(),
  renderer: { forceContextLoss: vi.fn() },
  fxaaPass: { enabled: true },
}));
vi.mock("skinview3d", () => {
  class Animation {
    update = viewer.updatePose;
  }
  return {
    SkinViewer: class {
      constructor() {
        Object.assign(this, viewer);
      }
      set zoom(value: number) {
        viewer.setZoom(value);
      }
    },
    IdleAnimation: Animation,
    WalkingAnimation: Animation,
    RunningAnimation: Animation,
    FlyingAnimation: Animation,
    WaveAnimation: Animation,
  };
});

const frames = new Map<number, FrameRequestCallback>();
const texture = {} as HTMLImageElement;

function tick(now: number) {
  for (const [id, draw] of [...frames]) {
    frames.delete(id);
    draw(now);
  }
}

beforeEach(() => {
  vi.clearAllMocks();
  viewer.playerObject.backEquipment = null;
  layer.forceSinglePass = false;
  viewer.playerObject.traverse.mockImplementation((apply) => apply({ material: layer }));
  let id = 0;
  vi.stubGlobal("requestAnimationFrame", (draw: FrameRequestCallback) => {
    frames.set(++id, draw);
    return id;
  });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => frames.delete(id));
});

afterEach(() => {
  frames.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function canvasStub() {
  return new EventTarget() as HTMLCanvasElement;
}

test("a translucent cape or skin keeps back-to-front blending", () => {
  const cape = vi.spyOn(viewer, "capeCanvas", "get").mockReturnValue(canvasWithAlpha(127));
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.skin(texture, "classic", vi.fn());
  expect(layer.forceSinglePass).toBe(true);
  renderer.cape(texture);
  expect(layer.forceSinglePass).toBe(false);
  renderer.cape(null);
  expect(layer.forceSinglePass).toBe(true);
  renderer.dispose();
  cape.mockRestore();

  const skin = vi.spyOn(viewer, "skinCanvas", "get").mockReturnValue(canvasWithAlpha(1));
  const translucent = new SkinRenderer(canvasStub(), 260, 340);
  translucent.skin(texture, "slim", vi.fn());
  expect(layer.forceSinglePass).toBe(false);
  translucent.dispose();
  skin.mockRestore();
});

test("large or unreadable textures render with normal blending", () => {
  const getImageData = vi.fn(() => {
    throw new DOMException("Canvas access denied", "SecurityError");
  });
  const canvas = { width: 256, height: 256, getContext: () => ({ getImageData }) };
  vi.spyOn(viewer, "skinCanvas", "get").mockReturnValue(canvas);
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.skin(texture, "classic", vi.fn());
  expect(getImageData).not.toHaveBeenCalled();
  expect(layer.forceSinglePass).toBe(false);
  canvas.width = 64;
  canvas.height = 64;
  const ready = vi.fn();
  renderer.skin(texture, "classic", ready);
  tick(0);
  expect(getImageData).toHaveBeenCalledOnce();
  expect(layer.forceSinglePass).toBe(false);
  expect(ready).toHaveBeenCalledOnce();
  renderer.dispose();
});

test("the first frame includes the skin, pose and cape without an empty render", () => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.pose("walk", false);
  renderer.cape(texture);
  renderer.resize(260, 340);
  tick(0);
  expect(viewer.render).not.toHaveBeenCalled();
  expect(viewer.setSize).not.toHaveBeenCalled();

  const ready = vi.fn();
  renderer.skin(texture, "slim", ready);
  renderer.resize(260, 320);
  renderer.pose("wave", false);
  expect(viewer.setSize).toHaveBeenCalledOnce();
  expect(frames.size).toBe(1);
  expect(ready).not.toHaveBeenCalled();
  tick(30);
  expect(viewer.render).toHaveBeenCalledOnce();
  expect(ready).toHaveBeenCalledOnce();
  expect(frames.size).toBe(0);
  renderer.dispose();
});

test("switching poses reuses the loaded cape and hidden windows stop drawing", () => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.skin(texture, "classic", vi.fn());
  renderer.cape(texture);
  renderer.pose("fly", false);
  expect(viewer.playerObject.backEquipment).toBe("elytra");
  renderer.pose("run", false);
  expect(viewer.playerObject.backEquipment).toBe("cape");
  expect(viewer.loadCape).toHaveBeenCalledOnce();
  renderer.play(true);
  for (let i = 0; i < 60; i++) tick((i * 1000) / 60);
  expect(viewer.render).toHaveBeenCalledTimes(30);
  renderer.play(false);
  tick(1000);
  expect(frames.size).toBe(0);
  renderer.cape(null);
  tick(1010);
  expect(viewer.resetCape).toHaveBeenCalledOnce();
  expect(frames.size).toBe(0);
  renderer.dispose();
});

test.each([60, 120, 240])("rotation follows a %i Hz screen up to 120 fps, then rests", (hz) => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  const rotate = viewer.controls.addEventListener.mock.calls.find(
    ([event]) => event === "change",
  )?.[1];
  viewer.controls.update.mockReturnValue(false);
  renderer.skin(texture, "classic", vi.fn());
  renderer.play(true);
  tick(0);
  viewer.render.mockClear();
  for (let i = 1; i <= hz; i++) {
    rotate();
    rotate();
    tick((i * 1000) / hz);
  }
  expect(viewer.render).toHaveBeenCalledTimes(Math.min(hz, 120));
  viewer.render.mockClear();
  for (let i = 1; i <= hz; i++) tick(1000 + (i * 1000) / hz);
  expect(viewer.render).toHaveBeenCalledTimes(30);
  renderer.dispose();
});

test("damping keeps the faster cadence until the last turn and never runs in still mode", () => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  const change = viewer.controls.addEventListener.mock.calls.find(
    ([event]) => event === "change",
  )?.[1];
  viewer.controls.update.mockReturnValueOnce(true).mockReturnValueOnce(false);
  renderer.skin(texture, "slim", vi.fn());
  renderer.play(true);
  tick(0);
  change();
  tick(9);
  tick(17);
  tick(26);
  expect(viewer.render).toHaveBeenCalledTimes(3);
  renderer.play(false);
  renderer.pose("idle", true);
  change();
  change();
  tick(40);
  expect(viewer.render).toHaveBeenCalledTimes(4);
  expect(viewer.controls.update).toHaveBeenCalledTimes(2);
  expect(frames.size).toBe(0);
  renderer.dispose();
});

test("flight fits extended wings in a narrow preview and keeps a distinct pose without motion", () => {
  const renderer = new SkinRenderer(canvasStub(), 222, 360);
  renderer.skin(texture, "classic", vi.fn());
  renderer.cape(texture);
  renderer.pose("fly", true);
  tick(0);
  expect(viewer.updatePose).toHaveBeenCalledWith(viewer.playerObject, 0);
  expect(viewer.playerObject.backEquipment).toBe("elytra");
  const narrowZoom = viewer.setZoom.mock.lastCall?.[0];
  expect(narrowZoom).toBeGreaterThan(0);
  expect(narrowZoom).toBeLessThan(0.5);
  renderer.cape(null);
  expect(viewer.setZoom).toHaveBeenLastCalledWith(narrowZoom);
  renderer.cape(texture);
  expect(viewer.setZoom).toHaveBeenLastCalledWith(narrowZoom);
  renderer.resize(320, 185);
  const wideZoom = viewer.setZoom.mock.lastCall?.[0];
  expect(wideZoom).toBeGreaterThan(narrowZoom);
  expect(wideZoom).toBe(0.8);
  renderer.cape(null);
  expect(viewer.setZoom).toHaveBeenLastCalledWith(wideZoom);
  renderer.cape(texture);
  renderer.pose("walk", true);
  expect(viewer.setZoom).toHaveBeenLastCalledWith(0.8);
  tick(50);
  expect(frames.size).toBe(0);
  renderer.dispose();
});

test("a context loss stops rendering until recovery and disposal cancels pending frames", () => {
  const canvas = canvasStub();
  const renderer = new SkinRenderer(canvas, 260, 340);
  renderer.skin(texture, undefined, vi.fn());
  renderer.play(true);
  canvas.dispatchEvent(new Event("webglcontextlost"));
  tick(100);
  expect(viewer.render).not.toHaveBeenCalled();
  canvas.dispatchEvent(new Event("webglcontextrestored"));
  tick(300);
  expect(viewer.render).toHaveBeenCalledOnce();
  renderer.dispose();
  expect(viewer.dispose).toHaveBeenCalledOnce();
  expect(viewer.renderer.forceContextLoss).toHaveBeenCalledOnce();
  expect(frames.size).toBe(0);
});
