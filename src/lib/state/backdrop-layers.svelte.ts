import { untrack } from "svelte";
import type { sceneOf } from "#lib/appearance.ts";
import type { Backdrop } from "./settings.svelte.ts";

export interface BackdropLayer {
  kind: Backdrop | "cover";
  cover?: string | null;
  scene?: ReturnType<typeof sceneOf>;
}

// Changing the key a second time mid-fade would discard the last opaque frame.
// Keep the newest request without compiling shaders for the intervening choices.
export class BackdropLayers {
  current: BackdropLayer = $state.raw({ kind: "none" });
  private fading = false;
  private next: BackdropLayer | null = null;

  constructor(initial: BackdropLayer) {
    this.current = initial;
  }

  show(layer: BackdropLayer, still: boolean) {
    if (this.fading && !still) {
      this.next = layer;
      return;
    }
    this.next = null;
    const current = untrack(() => this.current);
    if (layer.kind === current.kind && (layer.kind !== "cover" || layer.cover === current.cover)) {
      return;
    }
    this.fading = !still;
    this.current = layer;
  }

  finish() {
    this.fading = false;
    if (this.next) this.show(this.next, false);
  }
}
