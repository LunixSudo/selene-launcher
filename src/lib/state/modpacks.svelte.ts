import { api, type CatalogHit, type CatalogSort, type Instance, type Source } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { CatalogPages, projectKey } from "./catalog-search.svelte.ts";

export function installedPacks(hit: CatalogHit, instances: Instance[]) {
  return instances.filter(({ pack }) => pack?.source === hit.source && pack.projectId === hit.id);
}

export class Modpacks extends CatalogPages {
  source = $state<Source>("modrinth");
  query = $state("");
  sort = $state<CatalogSort>("downloads");
  gameVersion = $state("");
  releases = $state.raw<string[]>([]);
  releasesError = $state("");
  checkingReleases = $state(false);
  installing = $state<Record<string, true>>({});
  installError = $state("");
  latest = $state<Record<string, string | null>>({});
  checkErrors = $state<Record<string, string>>({});
  private checked = new Set<string>();

  schedule() {
    const { source, query, gameVersion, sort } = this;
    return this.start((page) => api.searchModpacks(source, query, gameVersion || null, sort, page));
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
      if (installed.length === 1 && !installed[0].pack?.installing) void this.check(hit);
    }
  }

  async check(hit: CatalogHit, retry = false) {
    const key = projectKey(hit);
    if (this.checked.has(key) && !retry) return;
    this.checked.add(key);
    delete this.checkErrors[key];
    try {
      const versions = await api.modpackVersions(hit.source, hit.id);
      const newest = versions.find((version) => version.release) ?? versions[0];
      this.latest[key] = newest?.id ?? null;
    } catch (error) {
      this.checkErrors[key] = describeError(error);
    }
  }

  async trackInstall(hit: CatalogHit, done: Promise<Instance | null>, errorMessage: () => string) {
    const key = projectKey(hit);
    this.installing[key] = true;
    this.installError = "";
    try {
      if (!(await done)) this.installError = errorMessage();
    } catch (error) {
      this.installError = describeError(error);
    } finally {
      delete this.installing[key];
    }
  }
}
