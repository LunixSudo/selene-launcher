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

/** Each instance, folder and world has its own list and pending operations. */
export class InstalledContent {
  files = $state.raw<InstalledFile[] | null>(null);
  updates = $state.raw<ContentUpdate[] | null>(null);
  checking = $state(false);
  updating = $state(false);
  installingMissing = $state(false);
  error = $state<string | null>(null);
  watchFailed = $state(false);

  menuFile = $state.raw<InstalledFile | null>(null);
  menuAt = $state.raw<{ x: number; y: number } | null>(null);
  details = $state.raw<{ file: InstalledFile; project: ProjectRef; view: ProjectView } | null>(
    null,
  );
  showingDetails = $state(false);
  enabling = $state.raw<InstalledFile | null>(null);
  warning = $state(false);

  private revision = 0;
  private loading = $state(false);
  private busy = false;
  private pending = false;
  private refresh: number | undefined;

  constructor(
    readonly instanceId: string,
    private readonly kind: ContentKind,
    private readonly world: string | null,
  ) {}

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
      this.pending = false;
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
    if (this.pending && !this.busy && !this.loading) void this.load();
  }

  async load(afterUpdate = false) {
    const revision = ++this.revision;
    this.loading = true;
    this.pending = false;
    this.error = null;
    this.updates = null;
    this.checking = false;
    try {
      const files = await api.installedContent(this.instanceId, this.kind, this.world);
      if (revision !== this.revision) return;
      this.files = files;
      if (afterUpdate) this.updates = [];
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    } finally {
      if (revision === this.revision) {
        this.loading = false;
        this.flushChanges();
      }
    }
  }

  get canCheckUpdates() {
    return !this.loading && !this.checking && !this.updating && Boolean(this.files?.length);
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

  async updateAll() {
    if (this.updating || !this.updates?.length) return 0;
    this.updating = true;
    this.error = null;
    try {
      const count = await api.updateContent(this.instanceId, this.kind, this.world);
      await this.load(true);
      return count;
    } catch (error) {
      this.error = describeError(error);
      return 0;
    } finally {
      this.updating = false;
    }
  }

  async installMissing(projects: ProjectRef[]) {
    if (this.installingMissing) return;
    this.installingMissing = true;
    this.error = null;
    try {
      await api.installContent(this.instanceId, this.kind, this.world, projects);
      await this.load();
    } catch (error) {
      this.error = describeError(error);
    } finally {
      this.installingMissing = false;
    }
  }

  async remove(file: InstalledFile) {
    try {
      await api.removeContent(this.instanceId, this.kind, this.world, file.fileName);
      await this.load();
    } catch (error) {
      this.error = describeError(error);
    }
  }

  async setEnabled(file: InstalledFile, enabled: boolean) {
    await api.setContentEnabled(this.instanceId, this.kind, this.world, file.fileName, enabled);
    await this.load();
  }
}
