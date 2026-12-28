import {
  type AddonFileRef,
  api,
  type CatalogHit,
  type CatalogItem,
  type ContentKind,
  type Loader,
  type ManualDownload,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { isCommonLoader } from "#lib/loaders.ts";
import { CatalogQueue, type PendingSelection } from "./catalog-queue.svelte.ts";
import { projectKey } from "./catalog-search.svelte.ts";

export const IRIS: CatalogItem = { source: "modrinth", id: "YL57xq9U" };

/** Downloads belong to the instance and keep running when the visible catalog changes. */
export class CatalogActions {
  private installed = $state.raw<Record<string, AddonFileRef> | null>(null);
  private deleting = $state(false);
  snapshotError = $state("");
  hasIris = $state<boolean | null>(null);
  irisError = $state("");
  manual = $state.raw<ManualDownload[]>([]);
  error = $state("");
  removing = $state.raw<{ title: string; file: AddonFileRef } | null>(null);
  confirmingRemove = $state(false);
  readonly queue = new CatalogQueue({
    writable: () => this.writable,
    eligible: (project, kind) => !this.alreadyInstalled(project, kind),
    reconnect: async () => {
      this.error = "";
      if (this.snapshotError) await this.refresh();
    },
    present: async (project, kind) => {
      const current = await api.installedProjects(
        this.instanceId,
        kind,
        this.targetWorld(kind),
        project.source,
      );
      return Object.hasOwn(current, projectKey(project));
    },
    check: (project, kind, queued) =>
      api.previewInstall(this.instanceId, kind, this.targetWorld(kind), [project], queued),
    write: (project, kind, ticket) => this.write(project, kind, ticket),
    failed: (title, error) => {
      this.error = `${title} · ${describeError(error)}`;
    },
  });
  private active = true;
  private installing = $state(false);
  private revision = 0;
  private irisRevision = 0;

  private kind: ContentKind = $state("mod");
  private world: string | null = $state(null);
  resumeWorld = $state<string | null>(null);
  private source: Source = $state("modrinth");

  constructor(
    private readonly instanceId: string,
    kind: ContentKind,
    world: string | null,
    public onChange: () => void,
    source: Source,
    private readonly blocked: (ownInstall: boolean) => boolean = () => false,
    private readonly loader?: Loader,
  ) {
    this.kind = kind;
    this.world = world;
    this.source = source;
  }

  restore(items: PendingSelection[], world: string | null) {
    this.resumeWorld = world;
    if (world && this.world !== world) {
      this.world = world;
      if (this.kind === "dataPack") this.installed = null;
    }
    this.queue.restore(items);
  }

  detach() {
    this.onChange = () => {};
    this.resumeWorld = this.queue.snapshot().some(({ kind }) => kind === "dataPack")
      ? this.world
      : null;
  }

  get destination() {
    return this.world;
  }

  select(kind: ContentKind, source: Source, world: string | null) {
    const changedWorld = kind === "dataPack" && this.world !== world;
    if (kind === this.kind && source === this.source && !changedWorld) return;
    this.revision++;
    this.irisRevision++;
    this.kind = kind;
    this.source = source;
    this.installed = null;
    this.hasIris = null;
    this.snapshotError = "";
    this.irisError = "";
    this.confirmingRemove = false;
    this.removing = null;
    if (changedWorld) {
      const previous = this.world;
      this.world = world;
      if (previous !== null) this.queue.withdraw("dataPack");
    }
  }

  dispose() {
    this.active = false;
    this.queue.dispose();
  }

  get reading() {
    return (
      this.installed === null && !this.snapshotError && (this.kind !== "dataPack" || !!this.world)
    );
  }

  get canChange() {
    return this.writable && this.installed !== null && !this.queue.preview;
  }

  private get writable() {
    return this.active && !this.snapshotError && !this.deleting && !this.blocked(this.installing);
  }

  get canRemove() {
    return this.canChange && !this.queue.active;
  }

  async refresh(keepSnapshot = false) {
    await Promise.all([
      this.kind === "shaderPack" ? this.checkIris(keepSnapshot) : undefined,
      this.readInstalled(keepSnapshot),
    ]);
  }

  async readInstalled(keepSnapshot = false) {
    if (!this.active || (this.kind === "dataPack" && !this.world)) return;
    const revision = ++this.revision;
    if (!keepSnapshot) this.installed = null;
    this.snapshotError = "";
    try {
      const installed = await api.installedProjects(
        this.instanceId,
        this.kind,
        this.targetWorld(this.kind),
        this.source,
      );
      if (this.active && revision === this.revision) this.installed = installed;
    } catch (error) {
      if (this.active && revision === this.revision) {
        this.installed = null;
        this.snapshotError = describeError(error);
      }
    }
  }

  // Iris is a Modrinth mod even when the shader catalog is set to CurseForge.
  async checkIris(keepSnapshot = false) {
    if (!this.active || this.kind !== "shaderPack") return;
    if (this.loader && !isCommonLoader(this.loader)) return;
    const revision = ++this.irisRevision;
    if (!keepSnapshot) this.hasIris = null;
    this.irisError = "";
    try {
      const mods = await api.installedProjects(this.instanceId, "mod", null, IRIS.source);
      if (this.active && revision === this.irisRevision)
        this.hasIris = Object.hasOwn(mods, projectKey(IRIS));
    } catch (error) {
      if (this.active && revision === this.irisRevision) {
        this.hasIris = null;
        this.irisError = describeError(error);
      }
    }
  }

  status(project: CatalogItem) {
    if (this.installed && Object.hasOwn(this.installed, projectKey(project))) return "done";
    return this.queue.status(project);
  }

  private alreadyInstalled(project: CatalogItem, kind: ContentKind) {
    if (kind === this.kind && this.installed)
      return Object.hasOwn(this.installed, projectKey(project));
    return kind === "mod" && this.hasIris === true && projectKey(project) === projectKey(IRIS);
  }

  requestInstall(project: CatalogItem & { title?: string }, kind = this.kind) {
    if (!this.canChange || this.status(project)) return;
    const iris =
      this.kind === "shaderPack" &&
      kind === "mod" &&
      this.hasIris === false &&
      projectKey(project) === projectKey(IRIS);
    if (!iris && (kind !== this.kind || project.source !== this.source)) return;
    if (!this.queue.active) this.error = "";
    return this.queue.requestInstall(project, kind);
  }

  private targetWorld(kind: ContentKind) {
    return kind === "dataPack" ? this.world : null;
  }

  private async write(project: CatalogItem, kind: ContentKind, ticket: number) {
    this.installing = true;
    let expired = false;
    try {
      const result = await api.installPlannedContent(
        this.instanceId,
        kind,
        this.targetWorld(kind),
        [project],
        ticket,
      );
      if (result === null) {
        expired = true;
        return false;
      }
      if (!this.active) return true;
      if (result.manual.length) {
        const links = [...this.manual, ...result.manual].map((file) => [file.url, file] as const);
        this.manual = [...new Map(links).values()];
      }
      this.onChange();
      return true;
    } finally {
      // A failed install may have added dependencies that a later item needs.
      if (this.active && !expired) await this.refresh(true);
      this.installing = false;
    }
  }

  askRemove(hit: CatalogHit) {
    if (!this.canRemove || this.status(hit) !== "done") return;
    const file = this.installed?.[projectKey(hit)];
    if (!file) return;
    this.removing = { title: hit.title, file };
    this.confirmingRemove = true;
  }

  async remove() {
    if (!this.canRemove || !this.removing || !this.confirmingRemove) return;
    this.deleting = true;
    try {
      await api.removeContent(
        this.instanceId,
        this.kind,
        this.targetWorld(this.kind),
        this.removing.file,
      );
      if (!this.active) return;
      this.onChange();
      await this.refresh();
    } finally {
      this.deleting = false;
    }
  }
}
