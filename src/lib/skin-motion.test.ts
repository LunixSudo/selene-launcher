import { PlayerObject } from "skinview3d";
import { expect, test } from "vitest";
import { SkinMotion } from "./skin-motion.ts";

test("the cape keeps its original facing throughout takeoff and landing", () => {
  const player = new PlayerObject();
  const motion = new SkinMotion(player);
  motion.pose("idle", false, false);
  const initial = player.cape.quaternion.clone();
  for (const pose of ["fly", "walk", "run", "fly", "idle"] as const) {
    motion.pose(pose, false, true);
    for (let frame = 0; frame < 24; frame++) {
      motion.advance(1 / 60);
      expect(player.cape.quaternion.angleTo(initial), pose).toBeLessThan(1);
    }
  }
});

test.each([true, false])(
  "gliding adapts to a narrow preview without tilting the body (still %s)",
  (still) => {
    const player = new PlayerObject();
    const motion = new SkinMotion(player);
    motion.pose("fly", still, false);
    const tilt = player.rotation.x;
    const { leftWing, rightWing } = player.elytra;
    const spread = leftWing.rotation.z;
    motion.fitFlight(1);
    expect(leftWing.rotation.z).toBeLessThan(spread);
    expect(leftWing.rotation.z).toBeGreaterThan(0.5);
    expect(rightWing.rotation.z).toBeCloseTo(-leftWing.rotation.z);
    expect(player.rotation.x).toBe(tilt);
    motion.fitFlight(1.5);
    expect(leftWing.rotation.z).toBeCloseTo(spread);
    expect(player.rotation.x).toBe(tilt);
  },
);

test("changing direction mid-flight starts at the displayed pose and settles on the next one", () => {
  const player = new PlayerObject();
  const motion = new SkinMotion(player);
  motion.pose("idle", false, false);
  motion.pose("fly", false, true);
  expect(motion.changing).toBe(true);
  expect(player.rotation.x).toBeCloseTo(0);
  motion.advance(0.13);
  const tilt = player.rotation.x;
  expect(tilt).toBeGreaterThan(0.1);
  expect(tilt).toBeLessThan(0.85);
  const head = player.skin.head.quaternion.clone();
  motion.pose("walk", false, true);
  expect(player.rotation.x).toBeCloseTo(tilt);
  expect(player.skin.head.quaternion.angleTo(head)).toBeCloseTo(0);
  for (let i = 0; i < 30; i++) motion.advance(1 / 60);
  expect(motion.changing).toBe(false);
  expect(player.rotation.x).toBeCloseTo(0);
  expect(player.position.y).toBeCloseTo(0);
});

test("reduced motion presents the complete glide in one paint and resets into other poses", () => {
  const player = new PlayerObject();
  const motion = new SkinMotion(player);
  motion.pose("fly", true, true);
  expect(motion.changing).toBe(false);
  expect(player.rotation.x).toBeGreaterThan(Math.PI / 4);
  expect(player.rotation.x).toBeLessThan(Math.PI / 2);
  expect(Math.abs(player.rotation.x + player.skin.head.rotation.x)).toBeLessThan(0.25);
  expect(player.elytra.leftWing.rotation.z).toBeGreaterThan(0.8);
  expect(player.elytra.rightWing.rotation.z).toBeCloseTo(-player.elytra.leftWing.rotation.z);
  motion.pose("idle", true, true);
  expect(player.rotation.x).toBeCloseTo(0);
  expect(player.skin.head.rotation.x).toBeCloseTo(0);
  expect(player.position.y).toBeCloseTo(0);
});

test("switching from a run blends the vertical offset without accumulating drift", () => {
  const player = new PlayerObject();
  const motion = new SkinMotion(player);
  motion.pose("run", false, false);
  const start = player.position.y;
  expect(Math.abs(start)).toBeGreaterThan(0.5);
  motion.pose("idle", false, true);
  expect(player.position.y).toBeCloseTo(start);
  for (let i = 0; i < 40; i++) motion.advance(1 / 60);
  expect(player.position.length()).toBeCloseTo(0);
  expect(player.rotation.z).toBeCloseTo(0);
  expect(player.skin.leftLeg.rotation.x).toBeCloseTo(0);
});
