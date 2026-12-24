import { convertFileSrc } from "@tauri-apps/api/core";
import { SvelteSet } from "svelte/reactivity";
import { api, type Screenshot } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

export function screenshotSrc(shot: Screenshot) {
  return `${convertFileSrc(shot.path)}?v=${encodeURIComponent(shot.takenAt ?? "")}-${shot.size}`;
}

export class ScreenshotGalleryState {
  shots = $state.raw<Screenshot[] | null>(null);
  loadError = $state("");
  error = $state("");
  copied = $state("");
  working = $state(false);
  deleting = $state.raw<Screenshot>();
  confirming = $state(false);
  index = $state(-1);
  readonly unreadable = new SvelteSet<Screenshot>();
  readonly selected = $derived(this.shots?.[this.index] ?? null);
  private active = true;
  private running = false;
  private refreshPending = false;
  private revision = 0;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(private readonly instanceId: string) {}

  connect() {
    this.active = true;
    void this.load();
    return () => {
      this.active = false;
      this.running = false;
      this.revision++;
      clearTimeout(this.timer);
    };
  }

  async setRunning(running: boolean) {
    if (!this.active || running === this.running) return;
    this.running = running;
    if (running) return;
    this.refreshPending = true;
    if (!this.working) await this.read();
  }

  load() {
    this.refreshPending = false;
    this.shots = null;
    this.unreadable.clear();
    this.index = -1;
    this.confirming = false;
    this.deleting = undefined;
    this.loadError = "";
    this.error = "";
    this.copied = "";
    clearTimeout(this.timer);
    return this.read();
  }

  private async read() {
    const revision = ++this.revision;
    try {
      const shots = await api.screenshots(this.instanceId);
      if (revision !== this.revision) return;
      this.loadError = "";
      this.update(shots);
    } catch (error) {
      if (revision === this.revision) this.loadError = describeError(error);
    } finally {
      if (revision === this.revision) this.refreshPending = false;
    }
  }

  private update(shots: Screenshot[]) {
    const current = this.shots;
    if (!current) {
      this.shots = shots;
      return;
    }

    const removed = new Map(current.map((shot) => [shot.path, shot]));
    const next = shots.map((shot) => {
      const old = removed.get(shot.path);
      if (!old || old.takenAt !== shot.takenAt || old.size !== shot.size || old.name !== shot.name)
        return shot;
      removed.delete(shot.path);
      return old;
    });
    if (next.length === current.length && next.every((shot, i) => shot === current[i])) return;

    const selected = this.selected;
    this.shots = next;
    this.index = selected ? next.indexOf(selected) : -1;
    if (this.deleting && removed.has(this.deleting.path)) {
      this.confirming = false;
      this.deleting = undefined;
    }
    for (const shot of removed.values()) {
      this.unreadable.delete(shot);
      if (this.copied === shot.name) this.copied = "";
    }
  }

  private startAction() {
    this.working = true;
    return ++this.revision;
  }

  private finishAction() {
    this.working = false;
    if (this.active && this.refreshPending) void this.read();
  }

  show(shot: Screenshot) {
    if (!this.active || this.working || this.confirming) return;
    this.select(this.shots?.indexOf(shot) ?? -1);
  }

  select(index: number) {
    if (!this.active || this.working || !this.shots?.[index]) return;
    this.error = "";
    this.index = index;
  }

  askDelete(shot: Screenshot) {
    if (!this.active || this.working || this.selected || !this.shots?.includes(shot)) return;
    this.error = "";
    this.deleting = shot;
    this.confirming = true;
  }

  async remove() {
    const shot = this.deleting;
    if (!this.active || this.working || !this.confirming || !shot || !this.shots?.includes(shot))
      return;
    const revision = this.startAction();
    try {
      await api.deleteScreenshot(this.instanceId, shot);
      if (revision !== this.revision) return;
      this.shots = this.shots.filter((item) => item !== shot);
      this.unreadable.delete(shot);
      this.confirming = false;
      this.deleting = undefined;
    } finally {
      this.finishAction();
    }
  }

  async run(action: "open" | "copy", shot: Screenshot) {
    if (!this.active || this.working || this.confirming || !this.shots?.includes(shot)) return;
    this.error = "";
    const revision = this.startAction();
    try {
      if (action === "open") {
        await api.openScreenshot(this.instanceId, shot);
      } else {
        const response = await fetch(screenshotSrc(shot));
        if (!response.ok) throw new Error("Cannot read screenshot");
        const image = await response.blob();
        if (revision !== this.revision) return;
        if (image.type !== "image/png") throw new Error("Expected a PNG screenshot");
        if (image.size !== shot.size) {
          this.error = describeError({ kind: "saveChanged", message: "Screenshot changed" });
          return;
        }
        await navigator.clipboard.write([new ClipboardItem({ "image/png": image })]);
        if (revision !== this.revision) return;
        clearTimeout(this.timer);
        this.copied = shot.name;
        this.timer = setTimeout(() => (this.copied = ""), 1500);
      }
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    } finally {
      this.finishAction();
    }
  }
}
