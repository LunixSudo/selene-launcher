import { getVersion } from "@tauri-apps/api/app";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type GameWindow, type LauncherConfig } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { replaceSettings, settings } from "./settings.svelte.ts";

export const WINDOW_SIZE = { min: 200, max: 2_147_483_647 } as const;

const FILE_FILTER = { name: "Selene Launcher", extensions: ["json"] };

export class LauncherSettings {
  config = $state.raw<LauncherConfig | null>(null);
  loading = $state(false);
  saving = $state(false);
  private transferJob = $state.raw<Promise<void>>();
  loadError = $state("");
  saveError = $state("");
  actionError = $state("");
  version = $state("");
  canUninstall = $state(false);
  private confirmed: LauncherConfig | null = null;
  private failed: LauncherConfig | null = null;
  private pending = Promise.resolve();

  get transferring() {
    return this.transferJob !== undefined;
  }

  async load() {
    if (this.config || this.loading || this.transferring) return;
    this.loading = true;
    this.loadError = "";
    try {
      this.confirmed = await api.config();
      this.config = this.confirmed;
    } catch (error) {
      this.loadError = describeError(error);
    } finally {
      this.loading = false;
    }
  }

  async loadAbout() {
    const [available, version] = await Promise.allSettled([api.canUninstall(), getVersion()]);
    this.canUninstall = available.status === "fulfilled" && available.value;
    this.version = version.status === "fulfilled" ? version.value : "";
  }

  setGameWindow(gameWindow: GameWindow) {
    return this.save({ gameWindow });
  }

  resize(side: "width" | "height", value: number) {
    const window = this.config?.gameWindow;
    if (
      window?.mode !== "custom" ||
      !Number.isInteger(value) ||
      value < WINDOW_SIZE.min ||
      value > WINDOW_SIZE.max ||
      value === window[side]
    )
      return;
    return this.save({ gameWindow: { ...window, [side]: value } });
  }

  save(changes: Partial<LauncherConfig>) {
    if (!this.config || this.transferring || this.loading) return;
    this.config = { ...this.config, ...changes };
    this.saveError = "";
    this.failed = null;
    if (!this.saving) this.pending = this.flush();
    return this.pending;
  }

  async finishSave() {
    if (this.transferJob) {
      await this.transferJob;
      return this.actionError;
    }
    if (!this.saving) return "";
    await this.pending;
    return this.saveError;
  }

  retrySave() {
    return this.failed ? this.save(this.failed) : undefined;
  }

  // While a write is in flight, further edits replace the queued snapshot.
  // Never send a later snapshot until the previous write has settled.
  private async flush() {
    this.saving = true;
    try {
      while (this.config && this.config !== this.confirmed) {
        const draft = this.config;
        try {
          await api.setConfig(draft);
          this.confirmed = draft;
        } catch (error) {
          if (this.config !== draft) continue;
          this.failed = draft;
          this.config = this.confirmed;
          this.saveError = describeError(error);
          break;
        }
      }
    } finally {
      this.saving = false;
    }
  }

  transfer(direction: "import" | "export") {
    if (this.loading || this.saving || this.transferring) return Promise.resolve();
    this.transferJob = this.transferFile(direction).finally(() => {
      this.transferJob = undefined;
    });
    return this.transferJob;
  }

  private async transferFile(direction: "import" | "export") {
    this.actionError = "";
    try {
      if (direction === "export") {
        const path = await save({
          defaultPath: "selene-launcher-settings.json",
          filters: [FILE_FILTER],
        });
        if (path) await api.exportSettings(path, $state.snapshot(settings));
      } else {
        const path = await open({ filters: [FILE_FILTER] });
        if (!path) return;
        const imported = await api.importSettings(path);
        this.confirmed = imported.launcher;
        this.config = this.confirmed;
        this.failed = null;
        this.loadError = "";
        this.saveError = "";
        replaceSettings(imported.interface);
      }
    } catch (error) {
      this.actionError = describeError(error);
    }
  }

  async run(action: "openDataFolder" | "openLogsFolder") {
    this.actionError = "";
    try {
      await api[action]();
    } catch (error) {
      this.actionError = describeError(error);
    }
  }
}

export const launcherSettings = new LauncherSettings();
