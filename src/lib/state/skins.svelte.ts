import { open } from "@tauri-apps/plugin-dialog";
import { inferModelType, loadImage, loadSkinToCanvas } from "skinview-utils";
import { untrack } from "svelte";
import { api, type SavedSkin, type SkinProfile, type SkinVariant } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { activeAccount, loadAccounts } from "./accounts.svelte.ts";
import {
  currentSkinProfile,
  refreshSkinProfile,
  rememberSkinProfile,
} from "./skin-profile.svelte.ts";

export class Skins {
  library = $state<SavedSkin[]>([]);
  selected = $state<string | null>(null);
  loading = $state(false);
  loaded = $state(false);
  loadError = $state("");
  profileError = $state("");
  actionError = $state("");
  busy = $state(false);
  writing = $state(false);
  saving = $state(false);
  savedUrl = $state<string | null>(null);
  account = $derived(activeAccount());
  profile = $derived(currentSkinProfile(this.account?.id));
  preview = $derived(this.library.find((skin) => skin.id === this.selected));
  canWrite = $derived(this.loaded && !this.loading && !this.busy && !this.writing);

  async load() {
    if (this.loading || this.writing) return;
    this.loading = true;
    this.loadError = "";
    try {
      this.library = await api.savedSkins();
      this.loaded = true;
    } catch (error) {
      this.loadError = describeError(error);
    } finally {
      this.loading = false;
    }
  }

  watchProfile(id?: string) {
    this.profileError = "";
    this.actionError = "";
    this.savedUrl = null;
    if (!id) return;
    let active = true;
    untrack(() => refreshSkinProfile(id))
      .then(() => {
        if (!active || this.account?.id !== id) return;
        const profile = this.profile;
        if (
          profile &&
          (this.account.name !== profile.name || this.account.skin !== (profile.skin?.url ?? null))
        ) {
          return loadAccounts();
        }
      })
      .catch((error) => {
        if (active) this.profileError = describeError(error);
      });
    return () => {
      active = false;
    };
  }

  apply(id: string) {
    return this.change(() => api.applySkin(id));
  }

  reset() {
    return this.change(() => api.resetSkin());
  }

  setCape(id: string) {
    return this.change(() => api.setCape(id === "none" ? null : id));
  }

  private async change(request: () => Promise<SkinProfile>) {
    if (this.busy || this.writing) return;
    const id = this.account?.id;
    const selected = this.selected;
    this.busy = true;
    this.actionError = "";
    try {
      const changed = await request();
      if (this.account?.id !== id || changed.id !== id) return;
      rememberSkinProfile(changed);
      if (this.selected === selected) this.selected = null;
      await loadAccounts();
    } catch (error) {
      if (this.account?.id === id) this.actionError = describeError(error);
    } finally {
      this.busy = false;
    }
  }

  private async write(action: () => Promise<void>) {
    if (!this.canWrite) return;
    this.writing = true;
    this.actionError = "";
    try {
      await action();
    } catch (error) {
      this.actionError = describeError(error);
    } finally {
      this.writing = false;
    }
  }

  private remember(skin: SavedSkin) {
    this.library = [skin, ...this.library.filter((item) => item.id !== skin.id)];
  }

  add() {
    return this.write(async () => {
      const path = await open({ filters: [{ name: t("skins.files"), extensions: ["png"] }] });
      if (!path) return;
      const added = await api.addSkin(path, "classic");
      this.remember(added);
      this.selected = added.id;
      const variant = await guessVariant(added.image);
      await this.writeVariant(added.id, variant);
    });
  }

  saveCurrent() {
    return this.write(async () => {
      const id = this.account?.id;
      const url = this.profile?.skin?.url;
      this.saving = true;
      try {
        this.remember(await api.saveCurrentSkin());
        if (this.account?.id === id && url) this.savedUrl = url;
      } finally {
        this.saving = false;
      }
    });
  }

  setVariant(id: string, variant: SkinVariant) {
    return this.write(() => this.writeVariant(id, variant));
  }

  private async writeVariant(id: string, variant: SkinVariant) {
    const skin = this.library.find((item) => item.id === id);
    if (!skin || skin.variant === variant) return;
    const previous = skin.variant;
    skin.variant = variant;
    try {
      await api.setSkinVariant(id, variant);
    } catch (error) {
      skin.variant = previous;
      throw error;
    }
  }

  remove(id: string) {
    return this.write(async () => {
      await api.removeSkin(id);
      this.library = this.library.filter((item) => item.id !== id);
      if (this.selected === id) this.selected = null;
    });
  }
}

/** Slim skins leave the outer pixels of the arms empty. */
async function guessVariant(image: string): Promise<SkinVariant> {
  try {
    const canvas = document.createElement("canvas");
    loadSkinToCanvas(canvas, await loadImage(image));
    return inferModelType(canvas) === "slim" ? "slim" : "classic";
  } catch {
    return "classic";
  }
}
