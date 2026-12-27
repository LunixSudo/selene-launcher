import type { SkinViewer } from "skinview3d";
import type { EquipmentLayer } from "./skin-equipment.ts";

const FLIGHT_ZOOM = 1.07;
const FRAME_LIMIT = 0.94;

export class SkinFraming {
  private readonly point;

  constructor(
    private readonly viewer: SkinViewer,
    private readonly wings: EquipmentLayer,
  ) {
    for (const mesh of this.wings.meshes) mesh.geometry.computeBoundingBox();
    this.point = viewer.camera.position.clone();
  }

  update(flying: boolean, elapsed: number | null, poseLimit?: number) {
    const { camera } = this.viewer;
    const limit = flying || this.wings.changing ? this.flightLimit() : Infinity;
    const target = flying ? Math.min(FLIGHT_ZOOM, poseLimit ?? limit) : 1;
    const gap = target - camera.zoom;
    if (!gap && camera.zoom <= limit) return;
    const next =
      elapsed === null || Math.abs(gap) < 0.001 ? target : target - gap * Math.exp(-elapsed / 90);
    camera.zoom = Math.min(next, limit);
    camera.updateProjectionMatrix();
  }

  readonly flightLimit = () => {
    // Keep both wings in the frame while hovering between capes so the camera stays put.
    const { camera, playerObject } = this.viewer;
    camera.updateMatrixWorld();
    playerObject.elytra.updateWorldMatrix(true, true);
    let extent = 0;
    for (const wing of this.wings.meshes) {
      const bounds = wing.geometry.boundingBox;
      if (!bounds) continue;
      const { min, max } = bounds;
      for (let i = 0; i < 8; i++) {
        const corner = this.point.set(
          i & 1 ? min.x : max.x,
          i & 2 ? min.y : max.y,
          i & 4 ? min.z : max.z,
        );
        corner.applyMatrix4(wing.matrixWorld).project(camera);
        extent = Math.max(extent, Math.abs(corner.x), Math.abs(corner.y));
      }
    }
    return extent ? (FRAME_LIMIT * camera.zoom) / extent : FLIGHT_ZOOM;
  };
}
