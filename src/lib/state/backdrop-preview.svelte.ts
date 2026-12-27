import { type BackdropDesign, createDesign, type LiveBackdrop } from "#lib/backdrops/designs.ts";
import { isShader, SHADER_BACKDROPS } from "#lib/backdrops.ts";
import { settings } from "./settings.svelte.ts";

export function backdropDesign(id: string) {
  return settings.customBackdrops.find((design) => design.id === id);
}

function adjacent<T>(options: readonly T[], current: T, direction: -1 | 1): T {
  const index = options.indexOf(current);
  const next = index < 0 ? (direction === 1 ? 0 : -1) : (index + direction) % options.length;
  return options.at(next) ?? current;
}

class BackdropPreview {
  active = $state(false);
  selected = $state<LiveBackdrop>("aurora");
  draft = $state<BackdropDesign | null>(null);
  confirming = $state(false);

  get kind() {
    return this.active ? (this.draft?.shader ?? this.selected) : null;
  }

  get editing() {
    return this.draft !== null && this.draft.id === this.selected;
  }

  open(mode: "preview" | "new" | "edit" = "preview") {
    this.selected = settings.backdrop === "none" ? "aurora" : settings.backdrop;
    const saved = backdropDesign(this.selected);
    this.draft = null;
    this.confirming = false;
    if (mode === "new") {
      const source = isShader(this.selected) ? this.selected : (saved ?? "aurora");
      this.draft = createDesign(settings.customBackdrops, source);
    } else if (mode === "edit" && saved) {
      this.draft = { ...saved };
    }
    this.active = true;
  }

  step(direction: -1 | 1) {
    if (!this.active || this.confirming) return;
    if (this.draft) {
      this.draft.shader = adjacent(SHADER_BACKDROPS, this.draft.shader, direction);
      return;
    }
    const ids = settings.customBackdrops.map((design) => design.id);
    this.selected = adjacent([...SHADER_BACKDROPS, ...ids], this.selected, direction);
  }

  close(apply = false) {
    if (!this.active) return;
    if (apply && this.draft && !this.confirming) {
      const name = this.draft.name.trim();
      if (!name) return;
      const design = { ...this.draft, name };
      const index = settings.customBackdrops.findIndex((entry) => entry.id === design.id);
      if (index < 0) settings.customBackdrops.push(design);
      else settings.customBackdrops[index] = design;
      settings.backdrop = design.id;
    } else if (apply && !this.draft) {
      settings.backdrop = this.selected;
    }
    this.active = false;
  }

  remove() {
    if (!this.active || !this.editing || !this.confirming) return;
    const saved = backdropDesign(this.selected);
    if (!saved) return;

    // Restore the original scene in every look that used this variation.
    const { id, shader } = saved;
    if (settings.backdrop === id) settings.backdrop = shader;
    for (const [instance, choice] of Object.entries(settings.instanceBackdrops)) {
      if (choice === id) settings.instanceBackdrops[instance] = shader;
    }
    for (const preset of settings.presets) {
      if (preset.look.backdrop === id) preset.look.backdrop = shader;
    }
    settings.customBackdrops = settings.customBackdrops.filter((design) => design.id !== id);
    this.active = false;
  }
}

export const backdropPreview = new BackdropPreview();
