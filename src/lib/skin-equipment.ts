import type { PlayerObject } from "skinview3d";

export type SkinMesh = PlayerObject["cape"]["cape"];
type Part = PlayerObject["children"][number];

const FADE_MS = 160;

function isMesh(part: Part): part is SkinMesh {
  return "isMesh" in part && part.isMesh === true;
}

export class EquipmentLayer {
  readonly meshes: SkinMesh[] = [];
  private progress = 0;
  private target = 0;

  constructor(private readonly group: Part) {
    group.visible = false;
    group.traverse((part) => {
      if (isMesh(part)) this.meshes.push(part);
    });
  }

  get changing() {
    return this.progress !== this.target;
  }

  show(visible: boolean, animate: boolean) {
    this.target = visible ? 1 : 0;
    if (!animate) this.advance(null);
  }

  advance(elapsed: number | null) {
    if (!this.changing) return;
    const step = elapsed === null ? 1 : elapsed / FADE_MS;
    const t = this.target ? Math.min(1, this.progress + step) : Math.max(0, this.progress - step);
    this.progress = t;
    this.group.visible = t > 0;
    const opacity = t * t * (3 - 2 * t);
    for (const mesh of this.meshes) {
      if (Array.isArray(mesh.material)) {
        for (const material of mesh.material) material.opacity = opacity;
      } else mesh.material.opacity = opacity;
    }
  }
}
