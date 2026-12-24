import {
  IdleAnimation,
  PlayerAnimation,
  type PlayerObject,
  RunningAnimation,
  WalkingAnimation,
  WaveAnimation,
} from "skinview3d";
import type { SkinAnimation } from "./state/settings.svelte.ts";

const BLEND_SECONDS = 0.28;
const FULL_SPREAD = 1;
const stillAt = { idle: 0, walk: 0.2, run: 0.1, fly: 0, wave: 0.5 };

class Glide extends PlayerAnimation {
  spread = FULL_SPREAD;

  protected override animate(player: PlayerObject) {
    const { skin, elytra } = player;
    const lift = Math.sin(this.progress * 1.8);
    player.position.y = -2.35 + lift * 0.55;
    player.rotation.x = 0.88 + lift * 0.025;
    skin.head.rotation.x = -0.74;
    skin.leftArm.rotation.z = 0.78;
    skin.rightArm.rotation.z = -0.78;
    skin.leftLeg.rotation.x = 0.035;
    skin.rightLeg.rotation.x = -0.035;
    elytra.leftWing.rotation.x = 0.35;
    elytra.leftWing.rotation.z = this.spread + lift * 0.025;
    elytra.updateRightWing();
  }
}

const poses = {
  idle: IdleAnimation,
  walk: WalkingAnimation,
  run: RunningAnimation,
  fly: Glide,
  wave: WaveAnimation,
};

function blendFrom(player: PlayerObject) {
  const { skin, elytra, cape } = player;
  const start = player.position.clone();
  const capePitch = cape.rotation.x;
  const joints = [
    player,
    skin.head,
    skin.leftArm,
    skin.rightArm,
    skin.leftLeg,
    skin.rightLeg,
    elytra.leftWing,
    elytra.rightWing,
  ].map(({ quaternion }) => ({ quaternion, from: quaternion.clone() }));
  let elapsed = 0;
  return (delta: number) => {
    elapsed += delta;
    if (elapsed >= BLEND_SECONDS) return true;
    const t = elapsed / BLEND_SECONDS;
    const remaining = 1 - t * t * (3 - 2 * t);
    player.position.lerp(start, remaining);
    // The cape faces backwards. Keep its fixed half-turn when blending the pitch.
    cape.rotation.x += (capePitch - cape.rotation.x) * remaining;
    for (const { quaternion, from } of joints) quaternion.slerp(from, remaining);
    return false;
  };
}

export class SkinMotion {
  private animation: PlayerAnimation = new IdleAnimation();
  private blend?: ReturnType<typeof blendFrom>;

  constructor(private readonly player: PlayerObject) {}

  get changing() {
    return !!this.blend;
  }

  pose(name: SkinAnimation, still: boolean, playing: boolean) {
    this.blend = playing && !still ? blendFrom(this.player) : undefined;
    this.animation = new poses[name]();
    if (name === "walk") this.animation.speed = 0.6;
    if (still) this.animation.progress = stillAt[name];
    if (!this.blend) this.reset();
    this.advance(0);
  }

  fitFlight(aspect: number) {
    if (!(this.animation instanceof Glide)) return;
    const spread = Math.max(0.55, Math.min(FULL_SPREAD, 0.6 + (aspect - 1) * 1.5));
    if (spread === this.animation.spread) return;
    this.animation.spread = spread;
    this.advance(0);
  }

  advance(seconds: number, measureTarget?: () => number) {
    // Each animation writes only the joints it moves.
    if (this.blend) this.reset();
    this.animation.update(this.player, seconds);
    const target = this.blend && measureTarget?.();
    if (this.blend?.(seconds)) this.blend = undefined;
    return target;
  }

  private reset() {
    this.player.resetJoints();
    this.player.position.set(0, 0, 0);
    this.player.rotation.set(0, 0, 0);
  }
}
