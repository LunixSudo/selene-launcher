import {
  api,
  type CatalogHit,
  type CatalogItem,
  type CatalogSort,
  type CategoryTag,
  type ContentKind,
  type Instance,
  type Loader,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { isCommonLoader } from "#lib/loaders.ts";
import { CatalogRequest, categoryTags, type LoadPage, MAX_SAVED_HITS } from "./catalog-cache.ts";
import { catalogAvailable } from "./catalogs.svelte.ts";

const SEARCH_DELAY_MS = 300;
const MAX_PAGES_WITHOUT_NEW_HITS = 3;

export class CatalogPreviews {
  filters?: {
    id: string;
    kind: ContentKind;
    source: Source;
    preferred: Source;
    query: string;
    sort: CatalogSort;
    categories: string[];
    position: { top: number };
  };
}

export function projectKey(item: CatalogItem): string {
  return `${item.source}:${item.id}`;
}

function savedSource(): Source {
  if (typeof window === "undefined") return "modrinth";
  try {
    if (localStorage.getItem("catalog-source") === "curseforge") return "curseforge";
  } catch {
    // Browsing still works with storage disabled.
  }
  return "modrinth";
}

export class CatalogPages {
  constructor(private readonly errorMessage = describeError) {}

  listKey = $state("");
  hits = $state.raw<CatalogHit[]>([]);
  loading = $state(false);
  hasMore = $state(false);
  error = $state("");
  position = { top: 0 };
  private resumeAt = 0;
  private request?: CatalogRequest;
  private next = 0;
  protected lastQuery = "";
  private readonly seen = new Set<string>();

  get canRestoreMore() {
    return this.hasMore && this.hits.length < MAX_SAVED_HITS;
  }

  protected queryDelay(query: string) {
    const typing = query !== "" && query !== this.lastQuery;
    this.lastQuery = query;
    return typing ? SEARCH_DELAY_MS : 0;
  }

  protected resume(query: string, top: number) {
    this.lastQuery = query;
    this.resumeAt = Number.isFinite(top) && top > 0 ? top : 0;
    this.position = { top: this.resumeAt };
  }

  protected start(load: LoadPage, delay: number, key: string) {
    this.position = { top: this.resumeAt };
    this.resumeAt = 0;
    const request = new CatalogRequest(key, load, this.position.top > 0);
    const { saved } = request;
    this.request = request;
    this.listKey = key;
    this.hits = saved?.hits ?? [];
    this.hasMore = saved?.hasMore ?? false;
    this.loading = !saved;
    this.error = "";
    this.next = saved?.next ?? 0;
    this.seen.clear();
    if (saved) {
      for (const hit of saved.hits) this.seen.add(projectKey(hit));
    }

    let timer: ReturnType<typeof setTimeout> | undefined;
    if (!saved) {
      if (delay > 0 && !request.started)
        timer = setTimeout(() => void this.fetchPage(request), delay);
      else void this.fetchPage(request);
    }
    return () => {
      clearTimeout(timer);
      if (this.request !== request) return;
      this.request = undefined;
      if (this.error) return;
      const { hits, next, hasMore } = this;
      request.leave(this.position.top ? { hits, next, hasMore } : undefined, this.loading);
    };
  }

  more() {
    if (!this.request || !this.hasMore || this.loading || this.error) return;
    return this.fetchPage(this.request);
  }

  retry() {
    if (!this.request || !this.error || this.loading) return;
    return this.fetchPage(this.request);
  }

  private async fetchPage(request: CatalogRequest) {
    if (this.request !== request) return;
    this.loading = true;
    this.error = "";
    try {
      // Skip gaps and stop if the provider keeps returning the same page.
      for (let skipped = 0; skipped < MAX_PAGES_WITHOUT_NEW_HITS; skipped++) {
        const result = await request.read(this.next);
        if (this.request !== request) return;
        this.next++;
        const added = result.hits.filter((hit) => {
          const key = projectKey(hit);
          if (this.seen.has(key)) return false;
          this.seen.add(key);
          return true;
        });
        if (!this.hits.length && (added.length || !result.hasMore)) {
          request.rememberFirst({ hits: added, hasMore: result.hasMore, next: this.next });
        }
        if (added.length) {
          this.hits = [...this.hits, ...added];
          this.hasMore = result.hasMore;
          return;
        }
        if (!result.hasMore) break;
      }
      this.hasMore = false;
    } catch (error) {
      if (this.request === request) this.error = this.errorMessage(error);
    } finally {
      if (this.request === request) this.loading = false;
    }
  }
}

export class CatalogSearch extends CatalogPages {
  private preferred = $state<Source>(savedSource());
  query = $state("");
  sort = $state<CatalogSort>("relevance");
  categories = $state.raw<CategoryTag[]>([]);
  categoriesFailed = $state(false);
  selected = $state<string[]>([]);
  private categoryRevision = 0;

  constructor(
    private readonly previews = new CatalogPreviews(),
    private readonly modLoader: () => Loader | undefined = () => undefined,
  ) {
    super();
    if (previews.filters) this.preferred = previews.filters.preferred ?? previews.filters.source;
  }

  get allowsCurseForge() {
    const loader = this.modLoader();
    return !loader || loader === "liteloader" || isCommonLoader(loader);
  }

  get source(): Source {
    return this.allowsCurseForge && catalogAvailable(this.preferred) ? this.preferred : "modrinth";
  }

  set source(value: Source) {
    this.preferred = value;
    try {
      localStorage.setItem("catalog-source", value);
    } catch {
      // The chosen source still works if we can't save the preference.
    }
  }

  loadCategories(kind: ContentKind, instanceId: string) {
    const saved = this.previews.filters;
    if (saved?.id === instanceId && saved.kind === kind && saved.source === this.source) {
      this.resume(saved.query, saved.position.top);
      this.query = saved.query;
      this.sort = saved.sort;
      this.selected = [...saved.categories];
    } else {
      this.selected = [];
    }
    void this.readCategories(kind);
    return () => {
      this.categoryRevision++;
    };
  }

  async readCategories(kind: ContentKind) {
    const source = this.source;
    const revision = ++this.categoryRevision;
    this.categories = [];
    this.categoriesFailed = false;
    try {
      const tags = await categoryTags(`${source}:${kind}`, () =>
        api.catalogCategories(kind, source),
      );
      if (revision !== this.categoryRevision) return;
      this.categories = tags;
      const available = this.selected.filter((id) => tags.some((tag) => tag.id === id));
      if (available.length !== this.selected.length) this.selected = available;
    } catch {
      if (revision === this.categoryRevision) this.categoriesFailed = true;
    }
  }

  schedule(instance: Pick<Instance, "id" | "version" | "loader">, kind: ContentKind) {
    const { id, version, loader } = instance;
    const { source, query, sort } = this;
    const categories = [...this.selected];
    const key = JSON.stringify([id, version, loader, kind, source, query, sort, categories]);
    const load = (page: number) =>
      api.searchCatalog(id, kind, source, query, categories, sort, page);
    const leave = this.start(load, this.queryDelay(query), key);
    this.previews.filters = {
      id,
      kind,
      source,
      preferred: this.preferred,
      query,
      sort,
      categories,
      position: this.position,
    };
    return leave;
  }
}
