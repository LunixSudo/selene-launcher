import { SHADER_BACKDROPS, type ShaderBackdrop } from "#lib/backdrops.ts";
import { settings } from "./settings.svelte.ts";

class BackdropPreview {
  kind = $state<ShaderBackdrop | null>(null);

  open() {
    this.kind = settings.backdrop === "none" ? "aurora" : settings.backdrop;
  }

  step(direction: -1 | 1) {
    if (!this.kind) return;
    const count = SHADER_BACKDROPS.length;
    const index = SHADER_BACKDROPS.indexOf(this.kind);
    this.kind = SHADER_BACKDROPS[(index + direction + count) % count];
  }

  close(apply = false) {
    if (apply && this.kind) settings.backdrop = this.kind;
    this.kind = null;
  }
}

export const backdropPreview = new BackdropPreview();
