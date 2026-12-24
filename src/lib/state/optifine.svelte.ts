import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api, type InstalledFile, type OptifineState } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import type { InstalledContent } from "./installed-content.svelte.ts";

const events = ["optifine-installed", "optifine-failed"];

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
  private subscription?: Promise<void>;

  constructor(private readonly list: InstalledContent) {}

  connect() {
    this.active = true;
    void this.ensureListening();
    return () => {
      this.active = false;
      this.revision++;
      this.previous = null;
      this.detach();
    };
  }

  private detach() {
    this.subscription = undefined;
    const stops = this.listeners;
    this.listeners = [];
    void Promise.allSettled(stops.map(async (stop) => stop()));
  }

  private ensureListening() {
    this.subscription ??= this.subscribe(this.listeners);
    return this.subscription;
  }

  private async subscribe(listeners: UnlistenFn[]) {
    try {
      for (const event of events) {
        const stop = await listen<string>(event, ({ payload }) => {
          if (listeners !== this.listeners || payload !== this.list.instanceId) return;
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
        if (listeners !== this.listeners) {
          await stop();
          return;
        }
        listeners.push(stop);
      }
    } catch (error) {
      if (listeners !== this.listeners) return;
      this.detach();
      this.error = describeError(error);
    }
  }

  filesChanged(files: InstalledFile[] | null) {
    if (!files) return;
    if (
      files.length === this.previous?.length &&
      files.every((file, index) => file.fileName === this.previous?.[index]?.fileName)
    )
      return;
    this.previous = files;
    void this.check();
  }

  async check() {
    if (!this.active) return;
    const revision = ++this.revision;
    this.error = "";
    if (this.listeners.length < events.length) await this.ensureListening();
    if (!this.active || !this.subscription || revision !== this.revision) return;
    try {
      const status = await api.optifineState(this.list.instanceId);
      if (revision === this.revision) this.status = status;
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    }
  }

  requestOpen() {
    if (
      this.list.files?.some(
        (file) =>
          file.enabled && /embeddium|rubidium/i.test(`${file.fileName} ${file.title ?? ""}`),
      )
    ) {
      this.clashing = true;
      return;
    }
    void this.open();
  }

  async open() {
    if (!this.active || this.opening || this.status !== "available") return;
    const revision = this.revision;
    this.opening = true;
    this.downloadFailed = false;
    this.error = "";
    try {
      await api.openOptifine(this.list.instanceId);
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    } finally {
      this.opening = false;
    }
  }
}
