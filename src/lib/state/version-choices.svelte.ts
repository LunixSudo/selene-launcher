import {
  api,
  type Instance,
  type Loader,
  type LoaderRelease,
  type VersionChange,
  type VersionSummary,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { preferredRelease } from "#lib/loaders.ts";

type Target = Pick<Instance, "version" | "loader">;

/** One session for creating an instance or changing its game version. */
export class VersionChoices {
  games = $state.raw<VersionSummary[] | null>(null);
  game = $state("");
  snapshots = $state(false);
  old = $state(false);
  error = $state("");
  loader = $state<Loader | null>(null);
  builds = $state.raw<LoaderRelease[] | null>(null);
  build = $state("");
  loaderError = $state("");
  checking = $state(false);
  preview = $state.raw<VersionChange | null>(null);
  checkError = $state("");
  private revision = 0;

  constructor(readonly current?: Pick<Instance, "id" | "version" | "loader">) {
    this.loader = current?.loader?.loader ?? null;
  }

  options = $derived.by(() => {
    const ids = (this.games ?? [])
      .filter(({ kind }) => kind === "release" || (kind === "snapshot" ? this.snapshots : this.old))
      .map(({ id }) => id);
    // The current snapshot may have disappeared from today's manifest.
    if (this.current && !ids.includes(this.current.version)) ids.unshift(this.current.version);
    return ids.map((value) => ({ value, label: value }));
  });

  target = $derived.by((): Target | null => {
    if (!this.game || (this.loader && !this.build)) return null;
    return {
      version: this.game,
      loader: this.loader ? { loader: this.loader, version: this.build } : null,
    };
  });

  get unchanged() {
    return (
      !!this.current &&
      this.game === this.current.version &&
      this.build === (this.current.loader?.version ?? "")
    );
  }

  async load() {
    this.error = "";
    try {
      this.games = await api.versions();
      const version = this.current?.version ?? this.options[0]?.value;
      if (!version) {
        this.error = t("errors.unknownVersion");
        return;
      }
      await this.chooseGame(version);
    } catch (error) {
      this.error = describeError(error);
    }
  }

  filter(group: "snapshots" | "old", show: boolean) {
    this[group] = show;
    if (!this.options.some(({ value }) => value === this.game)) {
      void this.chooseGame(this.options[0]?.value ?? "");
    }
  }

  chooseGame(version: string) {
    this.game = version;
    return this.loadBuilds();
  }

  chooseLoader(loader: Loader | null) {
    this.loader = loader;
    return this.loadBuilds();
  }

  async loadBuilds() {
    this.chooseBuild("");
    const revision = this.revision;
    this.builds = null;
    this.loaderError = "";
    if (!this.game || !this.loader) return;
    try {
      const builds = await api.loaderVersions(this.loader, this.game);
      if (revision !== this.revision) return;
      this.builds = builds;
      const keep = this.current?.version === this.game ? this.current.loader?.version : undefined;
      this.build =
        builds.find(({ version }) => version === keep)?.version ??
        preferredRelease(builds)?.version ??
        "";
    } catch (error) {
      if (revision === this.revision) this.loaderError = describeError(error);
    }
  }

  // Changing the target invalidates both finished and pending compatibility checks.
  chooseBuild(version: string) {
    this.revision++;
    this.build = version;
    this.preview = null;
    this.checkError = "";
    this.checking = false;
  }

  async check() {
    const target = this.target;
    if (!this.current || !target || this.unchanged || this.checking) return;
    const revision = this.revision;
    this.checkError = "";
    this.checking = true;
    try {
      const result = await api.previewVersionChange(this.current.id, target.version, target.loader);
      if (revision === this.revision) this.preview = result;
    } catch (error) {
      if (revision === this.revision) this.checkError = describeError(error);
    } finally {
      if (revision === this.revision) this.checking = false;
    }
  }
}
