import {
  type AddonFileRef,
  api,
  type CatalogHit,
  type CatalogItem,
  type ContentKind,
  type InstallPreview,
  type ManualDownload,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { projectKey } from "./catalog-search.svelte.ts";

export const IRIS: CatalogItem = { source: "modrinth", id: "YL57xq9U" };

interface Selection {
  project: CatalogItem;
  kind: ContentKind;
  world: string | null;
}

/** One instance, content tab and world. A pending confirmation belongs to this selection. */
export class CatalogActions {
  private installed = $state.raw<Record<string, AddonFileRef> | null>(null);
  private deleting = $state(false);
  snapshotError = $state("");
  hasIris = $state<boolean | null>(null);
  irisError = $state("");
  manual = $state.raw<ManualDownload[]>([]);
  error = $state("");
  preview = $state.raw<InstallPreview | null>(null);
  confirming = $state(false);
  removing = $state.raw<{ title: string; file: AddonFileRef } | null>(null);
  confirmingRemove = $state(false);
  pending = $state.raw<Selection | null>(null);
  private active = true;
  private installing = false;
  private revision = 0;
  private irisRevision = 0;

  constructor(
    private readonly instanceId: string,
    private readonly kind: ContentKind,
    private readonly world: string | null,
    private readonly onChange: () => void,
    private readonly source: Source,
  ) {}

  dispose() {
    this.active = false;
  }

  get reading() {
    return (
      this.installed === null && !this.snapshotError && (this.kind !== "dataPack" || !!this.world)
    );
  }

  get canChange() {
    return this.active && this.installed !== null && !this.pending && !this.deleting;
  }

  refresh() {
    if (this.kind === "shaderPack") void this.checkIris();
    return this.readInstalled();
  }

  async readInstalled() {
    if (!this.active || (this.kind === "dataPack" && !this.world)) return;
    const revision = ++this.revision;
    this.installed = null;
    this.snapshotError = "";
    try {
      const installed = await api.installedProjects(
        this.instanceId,
        this.kind,
        this.world,
        this.source,
      );
      if (this.active && revision === this.revision) this.installed = installed;
    } catch (error) {
      if (this.active && revision === this.revision) this.snapshotError = describeError(error);
    }
  }

  // Iris is a Modrinth mod even when the shader catalog is set to CurseForge.
  async checkIris() {
    if (!this.active || this.kind !== "shaderPack") return;
    const revision = ++this.irisRevision;
    this.hasIris = null;
    this.irisError = "";
    try {
      const mods = await api.installedProjects(this.instanceId, "mod", null, IRIS.source);
      if (this.active && revision === this.irisRevision)
        this.hasIris = Object.hasOwn(mods, projectKey(IRIS));
    } catch (error) {
      if (this.active && revision === this.irisRevision) this.irisError = describeError(error);
    }
  }

  status(project: CatalogItem) {
    if (this.pending && projectKey(this.pending.project) === projectKey(project)) return "busy";
    return this.installed && Object.hasOwn(this.installed, projectKey(project))
      ? "done"
      : undefined;
  }

  async requestInstall({ source, id }: CatalogItem, kind = this.kind) {
    if (!this.canChange) return;
    const project = { source, id };
    if (kind === this.kind) {
      if (source !== this.source || this.status(project) === "done") return;
    } else if (
      kind !== "mod" ||
      this.hasIris !== false ||
      projectKey(project) !== projectKey(IRIS)
    ) {
      return;
    }
    const world = kind === "dataPack" ? this.world : null;
    this.pending = { project, kind, world };
    this.error = "";
    try {
      const plan = await api.previewInstall(this.instanceId, kind, world, [project]);
      if (!this.active) return;
      if (plan.mods.every((file) => file.requested) && !plan.manual.length) {
        await this.install();
      } else {
        this.preview = plan;
        this.confirming = true;
      }
    } catch (error) {
      this.pending = null;
      this.error = describeError(error);
    }
  }

  async install() {
    if (!this.active || this.installing || !this.pending) return;
    const { project, kind, world } = this.pending;
    this.installing = true;
    this.preview = null;
    try {
      const result = await api.installContent(this.instanceId, kind, world, [project]);
      if (!this.active) return;
      this.manual = result.manual;
      this.onChange();
      await this.refresh();
    } catch (error) {
      this.error = describeError(error);
    } finally {
      this.pending = null;
      this.installing = false;
    }
  }

  cancelInstall() {
    if (this.installing) return;
    this.pending = null;
    this.preview = null;
  }

  askRemove(hit: CatalogHit) {
    if (!this.canChange || this.status(hit) !== "done") return;
    const file = this.installed?.[projectKey(hit)];
    if (!file) return;
    this.removing = { title: hit.title, file };
    this.confirmingRemove = true;
  }

  async remove() {
    if (!this.canChange || !this.removing || !this.confirmingRemove) return;
    this.deleting = true;
    try {
      await api.removeContent(this.instanceId, this.kind, this.world, this.removing.file);
      if (!this.active) return;
      this.onChange();
      await this.refresh();
    } finally {
      this.deleting = false;
    }
  }
}
