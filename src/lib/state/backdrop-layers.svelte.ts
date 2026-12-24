import { untrack } from "svelte";
import type { sceneOf } from "#lib/appearance.ts";
import type { Backdrop } from "./settings.svelte.ts";

export interface BackdropLayer {
  kind: Backdrop | "cover";
  mirror?: boolean;
  hue?: number;
  speed?: number;
  editing?: boolean;
  cover?: string | null;
  scene?: ReturnType<typeof sceneOf>;
}

// Changing the key a second time mid-fade would discard the last opaque frame.
// Keep the newest request without compiling shaders for the intervening choices.
export class BackdropLayers {
  current: BackdropLayer = $state.raw({ kind: "none" });
  key = $state(0);
  private fading = false;
  private next: BackdropLayer | null = null;

  constructor(initial: BackdropLayer) {
    this.current = initial;
  }

  show(layer: BackdropLayer, still: boolean) {
    const current = untrack(() => this.current);
    const sameScene =
      layer.kind === current.kind &&
      !!layer.mirror === !!current.mirror &&
      (layer.kind !== "cover" || layer.cover === current.cover);
    const sameHue = (layer.hue ?? 0) === (current.hue ?? 0);
    this.next = null;
    if (sameScene && (layer.editing || sameHue)) {
      if (!sameHue || layer.speed !== current.speed) this.current = layer;
      return;
    }
    if (this.fading && !still) {
      this.next = layer;
      return;
    }
    this.fading = !still;
    this.current = layer;
    this.key = untrack(() => this.key) + 1;
  }

  finish() {
    this.fading = false;
    if (this.next) this.show(this.next, false);
  }
}
