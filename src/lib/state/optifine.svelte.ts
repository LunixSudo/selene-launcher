import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api, type InstalledFile, type OptifineState } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import type { InstalledContent } from "./installed-content.svelte.ts";

export class Optifine {
  status = $state<OptifineState>("unavailable");
  error = $state("");
  downloadFailed = $state(false);
  opening = $state(false);
  clashing = $state(false);

  private revision = 0;
  private active = true;
  private previous: InstalledFile[] | null = null;
  private listeners: UnlistenFn[] = [];
  private listening = false;

  constructor(private readonly list: InstalledContent) {}

  connect() {
    void this.subscribe();
    return () => {
      this.active = false;
      this.revision++;
      this.detach();
    };
  }

  private detach() {
    this.listening = false;
    const stops = this.listeners.splice(0);
    void Promise.allSettled(stops.map(async (stop) => stop()));
  }

  private async subscribe() {
    this.listening = true;
    try {
      for (const event of ["optifine-installed", "optifine-failed"]) {
        const stop = await listen<string>(event, ({ payload }) => {
          if (!this.active || payload !== this.list.instanceId) return;
          this.revision++;
          this.downloadFailed = event === "optifine-failed";
          this.error = "";
          if (this.downloadFailed) {
            this.status = "available";
          } else {
            this.status = "installed";
            this.list.folderChanged();
          }
        });
        if (!this.active) {
          await stop();
          return;
        }
        this.listeners.push(stop);
      }
    } catch (error) {
      this.detach();
      if (this.active) this.error = describeError(error);
    }
  }

  filesChanged(files: InstalledFile[] | null) {
    if (!files) return;
    if (
      files.length === this.previous?.length &&
      files.every((file, index) => file.fileName === this.previous?.[index].fileName)
    )
      return;
    this.previous = files;
    void this.check();
  }

  async check() {
    if (!this.active) return;
    const revision = ++this.revision;
    this.error = "";
    if (!this.listening) await this.subscribe();
    if (!this.active || !this.listening || revision !== this.revision) return;
    try {
      const status = await api.optifineState(this.list.instanceId);
      if (revision === this.revision) this.status = status;
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    }
  }

  requestOpen() {
    if (
      this.list.files?.some((file) =>
        /embeddium|rubidium/i.test(`${file.fileName} ${file.title ?? ""}`),
      )
    ) {
      this.clashing = true;
      return;
    }
    void this.open();
  }

  async open() {
    if (!this.active || this.opening || this.status !== "available") return;
    this.opening = true;
    this.downloadFailed = false;
    try {
      await api.openOptifine(this.list.instanceId);
    } catch (error) {
      if (this.active) this.error = describeError(error);
    } finally {
      this.opening = false;
    }
  }
}
