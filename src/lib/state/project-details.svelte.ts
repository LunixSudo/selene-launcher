import {
  api,
  type ContentKind,
  type ProjectPage,
  type ProjectRef,
  type ProjectVersion,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

export type ProjectView = "about" | "versions";

interface Selection {
  instanceId: string;
  kind: ContentKind;
  world: string | null;
  project: ProjectRef;
  installedFile: string | null;
  installedVersion: string | null;
}

// A successful empty response is distinct from a request that can be retried.
class Section<T> {
  value = $state.raw<T>();
  error = $state("");
  private pending = false;

  constructor(private readonly request: () => Promise<T>) {}

  async load() {
    if (this.pending || this.value !== undefined) return;
    this.pending = true;
    this.error = "";
    try {
      this.value = await this.request();
    } catch (error) {
      this.error = describeError(error);
    } finally {
      this.pending = false;
    }
  }
}

/** Each opening gets its own results, including when the same project is reopened. */
export class ProjectDetails {
  readonly page: Section<ProjectPage>;
  readonly versions: Section<ProjectVersion[]>;
  view = $state<ProjectView>("about");
  expanded = $state.raw<{ id: string; log: Section<string> }>();
  busy = $state<string | null>(null);
  installError = $state("");

  private readonly logs = new Map<string, Section<string>>();
  private active = true;

  constructor(
    private readonly selection: Selection,
    startOn: ProjectView,
    private readonly onInstalled: () => void,
  ) {
    const { instanceId, kind, project } = selection;
    this.view = startOn;
    this.page = new Section(() => api.projectPage(kind, project));
    this.versions = new Section(() => api.projectVersions(instanceId, kind, project));
  }

  start() {
    void this.page.load();
    if (this.view === "versions") void this.versions.load();
    return () => {
      this.active = false;
    };
  }

  select(view: ProjectView) {
    this.view = view;
    if (view === "versions") void this.versions.load();
  }

  toggleChangelog(version: ProjectVersion) {
    if (this.expanded?.id === version.id) {
      this.expanded = undefined;
      return;
    }
    const { project } = this.selection;
    let log = this.logs.get(version.id);
    if (!log) {
      log = new Section(async () => {
        if (version.changelog !== null) return version.changelog;
        if (project.source === "modrinth") return "";
        return api.curseforgeChangelog(project.id, version.id);
      });
      this.logs.set(version.id, log);
    }
    this.expanded = { id: version.id, log };
    void log.load();
  }

  async install(version: ProjectVersion) {
    const { instanceId, kind, world, project, installedFile, installedVersion } = this.selection;
    if (
      !this.active ||
      !installedFile ||
      this.busy !== null ||
      version.versionNumber === installedVersion
    )
      return;
    this.busy = version.id;
    this.installError = "";
    try {
      await api.installVersion(instanceId, kind, world, project, version.id, installedFile);
    } catch (error) {
      if (this.active) this.installError = describeError(error);
      return;
    } finally {
      this.busy = null;
    }
    if (this.active) this.onInstalled();
  }
}
