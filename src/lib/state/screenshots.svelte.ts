import { convertFileSrc } from "@tauri-apps/api/core";
import { api, type Screenshot } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

export class ScreenshotGalleryState {
  shots = $state.raw<Screenshot[] | null>(null);
  loadError = $state("");
  error = $state("");
  copied = $state("");
  working = $state(false);
  private active = true;
  private revision = 0;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(private readonly instanceId: string) {}

  connect() {
    this.active = true;
    void this.load();
    return () => {
      this.active = false;
      this.revision++;
      clearTimeout(this.timer);
    };
  }

  async load() {
    const revision = ++this.revision;
    this.shots = null;
    this.loadError = "";
    this.error = "";
    this.copied = "";
    clearTimeout(this.timer);
    try {
      const shots = await api.screenshots(this.instanceId);
      if (revision === this.revision) this.shots = shots;
    } catch (error) {
      if (revision === this.revision) this.loadError = describeError(error);
    }
  }

  async run(action: "open" | "copy" | "delete", shot: Screenshot) {
    if (!this.active || this.working || !this.shots?.includes(shot)) return;
    this.working = true;
    this.error = "";
    const revision = this.revision;
    try {
      if (action === "open") {
        await api.openScreenshot(this.instanceId, shot.name);
      } else if (action === "delete") {
        await api.deleteScreenshot(this.instanceId, shot.name);
        if (revision === this.revision) this.shots = this.shots.filter((item) => item !== shot);
      } else {
        const response = await fetch(convertFileSrc(shot.path));
        if (!response.ok) throw new Error("Cannot read screenshot");
        const image = await response.blob();
        if (revision !== this.revision) return;
        if (image.type !== "image/png") throw new Error("Expected a PNG screenshot");
        await navigator.clipboard.write([new ClipboardItem({ "image/png": image })]);
        if (revision !== this.revision) return;
        clearTimeout(this.timer);
        this.copied = shot.name;
        this.timer = setTimeout(() => (this.copied = ""), 1500);
      }
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    } finally {
      this.working = false;
    }
  }
}
