import { SvelteMap } from "svelte/reactivity";
import { restoreAddonIcon } from "#lib/addon-icon.ts";
import {
  api,
  type ContentKind,
  type ContentUpdate,
  type InstalledFile,
  type ProjectRef,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { watchFolder } from "./content-watch.ts";
import type { ProjectView } from "./project-details.svelte.ts";

export const PREVIEW_ROWS = 24;

/** Keep only the first screen's labels when switching folders in the same instance. */
export class ContentPreviews {
  private rows = $state.raw(new SvelteMap<ContentKind, InstalledFile[] | null>());

  constructor(readonly instanceId: string) {}

  get(kind: ContentKind) {
    return this.rows.get(kind) ?? null;
  }

  remember(kind: ContentKind, files: InstalledFile[] | null) {
    if (kind === "dataPack") return;
    this.rows.set(
      kind,
      files?.slice(0, PREVIEW_ROWS).map((file) => ({
        ...file,
        project: null,
        issues: [],
        fitsVersion: null,
      })) ?? null,
    );
  }

  background(kind: ContentKind) {
    const rows = this.rows;
    return (files: InstalledFile[]) => {
      // Once a scan starts, ignore the initial summary even if the scan fails.
      if (rows !== this.rows || rows.has(kind) || kind === "dataPack") return;
      this.remember(kind, files);
      for (const { iconUrl } of files.slice(0, 8)) {
        if (iconUrl) void restoreAddonIcon(iconUrl);
      }
    };
  }

  clear() {
    this.rows = new SvelteMap();
  }
}

type Edit = "update" | "install" | "remove" | "toggle";

/** Each instance, folder and world has its own list and pending operations. */
export class InstalledContent {
  files = $state.raw<InstalledFile[] | null>(null);
  updates = $state.raw<ContentUpdate[] | null>(null);
  private readonly updatesByFile = $derived(
    new Map(this.updates?.map((update) => [update.fileName, update.to])),
  );
  checking = $state(false);
  private edit = $state<Edit | null>(null);
  removing = $state.raw<InstalledFile | null>(null);
  confirmingRemove = $state(false);
  error = $state<string | null>(null);
  watchFailed = $state(false);
  readFailed = $state(false);
  allowIconRequests = $state(false);

  menuFile = $state.raw<InstalledFile | null>(null);
  menuAt = $state.raw<{ x: number; y: number } | null>(null);
  details = $state.raw<{ file: InstalledFile; project: ProjectRef; view: ProjectView } | null>(
    null,
  );
  showingDetails = $state(false);
  enabling = $state.raw<InstalledFile | null>(null);
  warning = $state(false);

  private revision = 0;
  private frame = 0;
  private reading = $state.raw<Promise<InstalledFile[]> | null>(null);
  private busy = $state(false);
  private pending = false;
  private refresh: number | undefined;
  private opening?: ReturnType<typeof Promise.withResolvers<InstalledFile[] | null>>;
  readonly previews?: ContentPreviews;

  constructor(
    readonly instanceId: string,
    readonly kind: ContentKind,
    readonly world: string | null,
    previews?: ContentPreviews,
  ) {
    if (previews?.instanceId === instanceId) this.previews = previews;
  }

  get visibleFiles() {
    if (this.readFailed) return null;
    return this.files ?? this.previews?.get(this.kind) ?? null;
  }

  private display(files: InstalledFile[] | null) {
    this.files = files;
    this.previews?.remember(this.kind, files);
  }

  // Share only the initial scan. Later checks need to pick up changes outside the launcher.
  async initialHashes() {
    let scan: Promise<InstalledFile[] | null> | null = this.reading;
    if (!scan && this.revision === 0) {
      this.opening ??= Promise.withResolvers<InstalledFile[] | null>();
      scan = this.opening.promise;
    }
    const files = await scan;
    return files?.map((file) => file.sha1) ?? null;
  }

  show(file: InstalledFile, view: ProjectView) {
    if (!file.project) return;
    this.details = { file, project: file.project, view };
    this.showingDetails = true;
  }

  watch() {
    this.watchFailed = false;
    const stop = watchFolder(this.instanceId, this.kind, this.world, {
      ready: () => void this.load(),
      changed: () => this.folderChanged(),
      failed: () => {
        this.watchFailed = true;
      },
    });
    return () => {
      this.revision++;
      this.cancelLabels();
      this.reading = null;
      this.pending = false;
      this.opening?.resolve(null);
      this.opening = undefined;
      stop();
    };
  }

  sync(busy: boolean, refresh: number) {
    this.busy = busy;
    if (this.refresh !== undefined && this.refresh !== refresh) this.pending = true;
    this.refresh = refresh;
    this.flushChanges();
  }

  folderChanged() {
    this.pending = true;
    this.flushChanges();
  }

  // A download can change many files while the previous scan is still running.
  private flushChanges() {
    if (this.pending && !this.busy && !this.reading && !this.edit) void this.load();
  }

  async load(afterUpdate = false) {
    const revision = ++this.revision;
    let finished = false;
    this.cancelLabels();
    this.menuAt = null;
    this.warning = false;
    this.readFailed = false;
    this.pending = false;
    this.error = null;
    this.updates = null;
    this.checking = false;
    try {
      const preview = (local: InstalledFile[]) => {
        if (revision === this.revision && !finished) this.display(local);
      };
      const request = api.installedContent(this.instanceId, this.kind, this.world, preview);
      this.reading = request;
      this.opening?.resolve(request);
      this.opening = undefined;
      const files = await request;
      if (revision !== this.revision) return;
      this.display(files);
      if (afterUpdate) this.updates = [];
      if (files.some((file) => file.project || file.iconUrl)) this.scheduleLabels(revision, files);
    } catch (error) {
      if (revision === this.revision) {
        this.opening?.reject(error);
        this.opening = undefined;
        this.readFailed = true;
        this.display(null);
        this.error = describeError(error);
      }
    } finally {
      finished = true;
      if (revision === this.revision) {
        this.reading = null;
        this.flushChanges();
      }
    }
  }

  private cancelLabels() {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.allowIconRequests = false;
  }

  private scheduleLabels(revision: number, files: InstalledFile[]) {
    // Let Svelte update the checked rows and the browser paint them before loading labels.
    this.frame = requestAnimationFrame(() => {
      this.frame = requestAnimationFrame(() => {
        this.frame = 0;
        if (revision === this.revision) void this.refreshLabels(revision, files);
      });
    });
  }

  private async refreshLabels(revision: number, files: InstalledFile[]) {
    try {
      const hashes = files.filter((file) => file.project).map((file) => file.sha1);
      if (!hashes.length) return;
      const changes = await api.refreshInstalledLabels(hashes);
      if (revision !== this.revision || !Object.keys(changes).length) return;
      let changed = false;
      const updated = files.map((file) => {
        const label = changes[file.sha1];
        if (!label || (label.title === file.title && label.iconUrl === file.iconUrl)) return file;
        changed = true;
        return { ...file, ...label };
      });
      if (changed) this.display(updated);
    } catch {
      // The file list and its last known labels remain usable offline.
    } finally {
      if (revision === this.revision) this.allowIconRequests = true;
    }
  }

  get loading() {
    return !this.readFailed && (Boolean(this.reading) || this.files === null);
  }

  get updating() {
    return this.edit === "update";
  }

  get installingMissing() {
    return this.edit === "install";
  }

  get canEdit() {
    return !this.loading && !this.readFailed && !this.edit && !this.busy;
  }

  get canCheckUpdates() {
    return this.canEdit && !this.checking && Boolean(this.files?.length);
  }

  updateVersion(fileName: string) {
    return this.updatesByFile.get(fileName);
  }

  async checkUpdates() {
    if (!this.canCheckUpdates) return;
    const revision = this.revision;
    this.checking = true;
    this.error = null;
    try {
      const updates = await api.checkUpdates(this.instanceId, this.kind, this.world);
      if (revision === this.revision) this.updates = updates;
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    } finally {
      if (revision === this.revision) this.checking = false;
    }
  }

  // Include file events from the write in the same refresh. Discard results from
  // a closed list so they can't overwrite labels when the list reopens.
  private async change<T>(edit: Edit, write: () => Promise<T>) {
    if (!this.canEdit) return;
    const revision = this.revision;
    this.edit = edit;
    this.error = null;
    try {
      const result = await write();
      if (revision === this.revision) await this.load(edit === "update");
      return result;
    } catch (error) {
      if (revision !== this.revision) return;
      if (edit === "toggle" || edit === "remove") throw error;
      this.error = describeError(error);
      return;
    } finally {
      this.edit = null;
      this.flushChanges();
    }
  }

  async updateAll() {
    if (!this.updates?.length) return 0;
    const count = await this.change("update", () =>
      api.updateContent(this.instanceId, this.kind, this.world),
    );
    return count ?? 0;
  }

  async installMissing(projects: ProjectRef[]) {
    await this.change("install", () =>
      api.installContent(this.instanceId, this.kind, this.world, projects),
    );
  }

  async remove({ fileName, sha1 }: InstalledFile) {
    await this.change("remove", () =>
      api.removeContent(this.instanceId, this.kind, this.world, { fileName, sha1 }),
    );
  }

  async setEnabled(file: InstalledFile, enabled: boolean) {
    await this.change("toggle", () =>
      api.setContentEnabled(this.instanceId, this.kind, this.world, file.fileName, enabled),
    );
  }
}
