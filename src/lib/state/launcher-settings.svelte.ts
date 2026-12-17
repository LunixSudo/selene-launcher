import { getVersion } from "@tauri-apps/api/app";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type GameWindow, type LauncherConfig } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { replaceSettings, settings } from "./settings.svelte.ts";

const FILE_FILTER = { name: "Selene Launcher", extensions: ["json"] };

export class LauncherSettings {
  config = $state.raw<LauncherConfig | null>(null);
  loading = $state(false);
  saving = $state(false);
  transferring = $state(false);
  loadError = $state("");
  saveError = $state("");
  actionError = $state("");
  version = $state("");
  canUninstall = $state(false);
  private confirmed: LauncherConfig | null = null;
  private failed: LauncherConfig | null = null;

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

  resize(window: GameWindow, side: "width" | "height", value: number) {
    if (window.mode === "custom" && Number.isFinite(value) && value >= 200) {
      return this.save({ gameWindow: { ...window, [side]: Math.round(value) } });
    }
  }

  save(changes: Partial<LauncherConfig>) {
    if (!this.config || this.transferring || this.loading) return;
    this.config = { ...this.config, ...changes };
    this.saveError = "";
    this.failed = null;
    if (!this.saving) return this.flush();
  }

  retrySave() {
    if (this.failed) return this.save(this.failed);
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

  async transfer(direction: "import" | "export") {
    if (this.loading || this.saving || this.transferring) return;
    this.transferring = true;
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
    } finally {
      this.transferring = false;
    }
  }

  async run(action: "openDataFolder" | "openLogsFolder" | "uninstallLauncher") {
    this.actionError = "";
    try {
      await api[action]();
    } catch (error) {
      this.actionError = describeError(error);
    }
  }
}

export const launcherSettings = new LauncherSettings();
