import { SvelteMap } from "svelte/reactivity";
import { api, type Loader } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import {
  type CommonLoader,
  isCommonLoader,
  LOADERS,
  loaderOptions,
  preferredRelease,
} from "#lib/loaders.ts";

interface Result {
  version?: string;
  error?: string;
}

export class SetupLoaders {
  private game = "";
  private generation = 0;
  private preferred: CommonLoader = "fabric";
  private readonly results = new SvelteMap<CommonLoader, Result>();

  selected = $state<CommonLoader | null>(null);
  options = $state.raw<readonly CommonLoader[]>(LOADERS);
  loading = $derived(this.results.size < this.options.length);
  failed = $derived(this.options.filter((loader) => this.results.get(loader)?.error));
  error = $derived(
    !this.selected && !this.loading && this.failed[0]
      ? this.results.get(this.failed[0])?.error
      : null,
  );

  get target() {
    const loader = this.selected;
    const version = loader && this.results.get(loader)?.version;
    return loader && version ? { loader, version } : null;
  }

  available(loader: CommonLoader) {
    return !!this.results.get(loader)?.version;
  }

  pending(loader: CommonLoader) {
    return this.options.includes(loader) && !this.results.has(loader);
  }

  choose(loader: CommonLoader) {
    if (!this.available(loader)) return;
    this.preferred = loader;
    this.selected = loader;
  }

  load(game: string, available?: readonly Loader[]) {
    const options = game ? loaderOptions(available).filter(isCommonLoader) : [];
    if (
      game === this.game &&
      options.length === this.options.length &&
      options.every((loader, index) => loader === this.options[index])
    )
      return;
    this.game = game;
    this.options = options;
    this.generation++;
    this.selected = null;
    this.results.clear();
    for (const loader of options) void this.check(loader);
  }

  retry() {
    for (const loader of this.failed) {
      this.results.delete(loader);
      void this.check(loader);
    }
  }

  private async check(loader: CommonLoader) {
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
    const preferred = this.options.includes(this.preferred) ? this.preferred : this.options[0];
    if (this.selected || !preferred || this.pending(preferred)) return;
    this.selected = this.available(preferred)
      ? preferred
      : (this.options.find((name) => this.available(name)) ?? null);
  }
}
