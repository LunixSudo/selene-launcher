import {
  api,
  type CatalogHit,
  type CatalogSort,
  type Instance,
  type PackVersion,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { CatalogPages, projectKey } from "./catalog-search.svelte.ts";
import { catalogAvailable } from "./catalogs.svelte.ts";

export function installedPacks(hit: CatalogHit, instances: Instance[]) {
  return instances.filter(({ pack }) => pack?.source === hit.source && pack.projectId === hit.id);
}

function preferredVersion(versions: PackVersion[]) {
  return versions.find((version) => version.release) ?? versions[0];
}

/** One dialog opening. Selections are valid only in the current project's results. */
export class ModpackVersions {
  items = $state.raw<PackVersion[] | null>(null);
  value = $state("");
  error = $state("");
  selected = $derived(this.items?.find((version) => version.id === this.value));
  private loading = false;

  constructor(
    private readonly source: Source,
    private readonly projectId: string,
    private readonly gameVersion: string,
  ) {}

  async load() {
    if (this.loading) return;
    this.loading = true;
    this.items = null;
    this.value = "";
    this.error = "";
    try {
      const versions = await api.modpackVersions(this.source, this.projectId);
      this.items = versions;
      const fitting = this.gameVersion
        ? versions.filter((version) => version.gameVersions.includes(this.gameVersion))
        : [];
      this.value = preferredVersion(fitting.length ? fitting : versions)?.id ?? "";
    } catch (error) {
      this.error = describeError(error);
    } finally {
      this.loading = false;
    }
  }
}

export class Modpacks extends CatalogPages {
  source = $state<Source>("modrinth");
  query = $state("");
  sort = $state<CatalogSort>("downloads");
  gameVersion = $state("");
  releases = $state.raw<string[]>([]);
  releasesError = $state("");
  checkingReleases = $state(false);
  latest = $state<Record<string, string | null>>({});
  checkErrors = $state<Record<string, string>>({});
  private checked = new Set<string>();

  capture() {
    const { query, source, sort, gameVersion, position } = this;
    return { query, source, sort, gameVersion, top: position.top };
  }

  restore(view: ReturnType<Modpacks["capture"]>) {
    if (!catalogAvailable(view.source)) return;
    this.query = view.query;
    this.source = view.source;
    this.sort = view.sort;
    this.gameVersion = view.gameVersion;
    this.resume(view.query, view.top);
  }

  schedule() {
    const { source, query, gameVersion, sort } = this;
    return this.start(
      (page) => api.searchModpacks(source, query, gameVersion || null, sort, page),
      this.queryDelay(query),
      JSON.stringify(["modpacks", source, query, gameVersion, sort]),
    );
  }

  async loadReleases() {
    if (this.checkingReleases) return;
    this.checkingReleases = true;
    this.releasesError = "";
    try {
      const all = await api.versions();
      this.releases = all.filter((entry) => entry.kind === "release").map((entry) => entry.id);
    } catch (error) {
      this.releasesError = describeError(error);
    } finally {
      this.checkingReleases = false;
    }
  }

  checkInstalled(instances: Instance[]) {
    for (const hit of this.hits) {
      const installed = installedPacks(hit, instances);
      if (installed.length === 1 && !installed[0]?.pack?.installing) void this.check(hit);
    }
  }

  async check(hit: CatalogHit, retry = false) {
    const key = projectKey(hit);
    if (this.checked.has(key) && (!retry || !this.checkErrors[key])) return;
    this.checked.add(key);
    delete this.checkErrors[key];
    try {
      const versions = await api.modpackVersions(hit.source, hit.id);
      this.latest[key] = preferredVersion(versions)?.id ?? null;
    } catch (error) {
      this.checkErrors[key] = describeError(error);
    }
  }
}
