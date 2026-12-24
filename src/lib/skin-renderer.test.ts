import { PlayerObject } from "skinview3d";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { SkinRenderer } from "./skin-renderer.ts";

function canvasWithAlpha(alpha: number) {
  const data = new Uint8ClampedArray([0, 0, 0, 0, 10, 20, 30, alpha]);
  return { width: 2, height: 1, getContext: () => ({ getImageData: () => ({ data }) }) };
}

const player = new PlayerObject();
const camera = {
  zoom: 1,
  aspect: 1,
  position: player.position.clone(),
  matrixWorldInverse: player.matrix.clone().makeTranslation(0, 0, -49),
  projectionMatrix: player.matrix.clone(),
  updateMatrixWorld() {},
  updateProjectionMatrix() {
    const top = Math.tan((25 * Math.PI) / 180) / this.zoom;
    const right = top * this.aspect;
    this.projectionMatrix.makePerspective(-right, right, top, -top, 1, 1000);
  },
};

const viewer = {
  camera,
  controls: { addEventListener: vi.fn(), removeEventListener: vi.fn(), update: vi.fn() },
  playerWrapper: { rotation: { y: 0 }, position: { y: 0 }, scale: { set: vi.fn() } },
  playerObject: player,
  get skinCanvas() {
    return canvasWithAlpha(255);
  },
  get capeCanvas() {
    return canvasWithAlpha(255);
  },
  loadSkin: vi.fn(),
  loadCape: vi.fn(),
  resetCape: vi.fn(),
  setSize: vi.fn((width: number, height: number) => {
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
  }),
  render: vi.fn(),
  dispose: vi.fn(),
  renderer: { forceContextLoss: vi.fn() },
  fxaaPass: { enabled: true },
};
const layer = viewer.playerObject.cape.cape.material;
if (Array.isArray(layer)) throw new Error("Expected one cape material");

vi.mock("skinview3d", async (load) => ({
  ...(await load<typeof import("skinview3d")>()),
  SkinViewer: class {
    zoom = 0.8;

    constructor({ width, height }: { width: number; height: number }) {
      Object.assign(this, viewer);
      camera.zoom = 1;
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
    }
  },
}));

const frames = new Map<number, FrameRequestCallback>();

test("a late cape fades in, survives a quick reversal and is released only after fading out", () => {
  const renderer = new SkinRenderer(canvasStub(), 476, 360);
  renderer.skin(texture, "classic", vi.fn());
  renderer.play(true);
  tick(0);
  renderer.cape(texture);
  tick(17);
  expect(layer.opacity).toBeGreaterThan(0);
  expect(layer.opacity).toBeLessThan(0.5);
  for (let i = 2; i <= 12; i++) tick(i * 17);
  expect(layer.opacity).toBe(1);
  renderer.cape(null);
  tick(221);
  expect(layer.opacity).toBeLessThan(1);
  expect(layer.opacity).toBeGreaterThan(0);
  expect(viewer.resetCape).not.toHaveBeenCalled();
  renderer.cape(texture);
  tick(238);
  expect(viewer.loadCape).toHaveBeenCalledOnce();
  renderer.pose("fly", false);
  for (let i = 15; i <= 18; i++) tick(i * 17);
  expect(player.elytra.visible).toBe(true);
  expect(player.cape.visible).toBe(true);
  expect(layer.opacity).toBeGreaterThan(0);
  expect(layer.opacity).toBeLessThan(1);
  for (let i = 19; i <= 30; i++) tick(i * 17);
  expect(player.elytra.visible).toBe(true);
  expect(player.cape.visible).toBe(false);
  renderer.cape(null);
  for (let i = 31; i <= 45; i++) tick(i * 17);
  expect(viewer.resetCape).toHaveBeenCalledOnce();
  expect(player.backEquipment).toBeNull();
  renderer.dispose();
});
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
  viewer.playerObject.resetJoints();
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

test("turning with motion disabled paints one frame at the chosen angle", () => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.skin(texture, "classic", vi.fn());
  renderer.pose("idle", true);
  tick(0);
  const start = viewer.playerWrapper.rotation.y;
  renderer.turn(1);
  renderer.turn(1);
  tick(17);
  expect(viewer.playerWrapper.rotation.y).toBeCloseTo(start + Math.PI / 2);
  expect(viewer.render).toHaveBeenCalledTimes(2);
  expect(frames.size).toBe(0);
  renderer.dispose();
});

test("keyboard turns reverse in flight and settle when animation stops", () => {
  const renderer = new SkinRenderer(canvasStub(), 260, 340);
  renderer.skin(texture, "classic", vi.fn());
  renderer.play(true);
  tick(0);
  const start = viewer.playerWrapper.rotation.y;
  renderer.turn(-1);
  tick(17);
  const turning = viewer.playerWrapper.rotation.y;
  expect(turning).toBeLessThan(start);
  expect(turning).toBeGreaterThan(start - Math.PI / 4);
  renderer.turn(1);
  tick(34);
  expect(viewer.playerWrapper.rotation.y).toBeGreaterThan(turning);
  renderer.play(false);
  tick(51);
  expect(viewer.playerWrapper.rotation.y).toBeCloseTo(start);
  expect(frames.size).toBe(0);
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
  expect(viewer.playerObject.rotation.x).toBeGreaterThan(Math.PI / 4);
  expect(viewer.playerObject.backEquipment).toBe("elytra");
  const narrowZoom = camera.zoom;
  expect(narrowZoom).toBeGreaterThan(0.5);
  expect(narrowZoom).toBeLessThan(1);
  renderer.cape(null);
  tick(10);
  expect(camera.zoom).toBeCloseTo(narrowZoom);
  renderer.cape(texture);
  tick(20);
  expect(camera.zoom).toBeCloseTo(narrowZoom);
  renderer.resize(320, 185);
  tick(30);
  const wideZoom = camera.zoom;
  expect(wideZoom).toBeGreaterThanOrEqual(1);
  renderer.cape(null);
  tick(40);
  expect(camera.zoom).toBeCloseTo(wideZoom);
  renderer.cape(texture);
  renderer.pose("walk", true);
  tick(50);
  expect(camera.zoom).toBe(1);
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
