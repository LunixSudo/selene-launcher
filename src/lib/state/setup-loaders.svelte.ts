import { SvelteMap } from "svelte/reactivity";
import { api, type Loader, type LoaderVersion } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { LOADERS, preferredRelease } from "#lib/loaders.ts";

interface Result {
  version?: string;
  error?: string;
}

export class SetupLoaders {
  private game = "";
  private generation = 0;
  private preferred: Loader = "fabric";
  private readonly results = new SvelteMap<Loader, Result>();

  selected = $state<Loader | null>(null);
  loading = $derived(this.results.size < LOADERS.length);
  failed = $derived(LOADERS.filter((loader) => this.results.get(loader)?.error));
  error = $derived(
    !this.selected && !this.loading && this.failed[0]
      ? this.results.get(this.failed[0])?.error
      : null,
  );

  get target(): LoaderVersion | null {
    const loader = this.selected;
    const version = loader && this.results.get(loader)?.version;
    return loader && version ? { loader, version } : null;
  }

  available(loader: Loader) {
    return !!this.results.get(loader)?.version;
  }

  pending(loader: Loader) {
    return !this.results.has(loader);
  }

  choose(loader: Loader) {
    if (!this.available(loader)) return;
    this.preferred = loader;
    this.selected = loader;
  }

  load(game: string) {
    if (!game || game === this.game) return;
    this.game = game;
    this.generation++;
    this.selected = null;
    this.results.clear();
    for (const loader of LOADERS) void this.check(loader);
  }

  retry() {
    for (const loader of this.failed) {
      this.results.delete(loader);
      void this.check(loader);
    }
  }

  private async check(loader: Loader) {
    const generation = this.generation;
    let result: Result;
    try {
      const releases = await api.loaderVersions(loader, this.game);
      result = { version: preferredRelease(releases)?.version };
    } catch (error) {
      result = { error: describeError(error) };
    }
    if (generation !== this.generation) return;
    this.results.set(loader, result);
    if (this.selected || this.pending(this.preferred)) return;
    this.selected = this.available(this.preferred)
      ? this.preferred
      : (LOADERS.find((name) => this.available(name)) ?? null);
  }
}
