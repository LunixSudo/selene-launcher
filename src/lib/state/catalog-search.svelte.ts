import {
  api,
  type CatalogHit,
  type CatalogItem,
  type CatalogPage,
  type CatalogSort,
  type CategoryTag,
  type ContentKind,
  type Instance,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

const SEARCH_DELAY_MS = 300;
const PREVIEW_AGE_MS = 30_000;
const PREVIEW_LIMIT = 8;

function recentResults<T>() {
  const entries = new Map<string, { started: number; result: Promise<T> }>();
  return (key: string, load: () => Promise<T>) => {
    const now = performance.now();
    const entry = entries.get(key);
    if (entry && now - entry.started < PREVIEW_AGE_MS) return entry.result;

    const result = load();
    entries.delete(key);
    entries.set(key, { started: now, result });
    if (entries.size > PREVIEW_LIMIT) {
      const oldest = entries.keys().next();
      if (!oldest.done) entries.delete(oldest.value);
    }
    void result.catch(() => {
      if (entries.get(key)?.result === result) entries.delete(key);
    });
    return result;
  };
}

/** Navigation within one instance may reuse listings, never the state of files on disk. */
export class CatalogPreviews {
  readonly firstPage = recentResults<CatalogPage>();
  readonly categories = recentResults<CategoryTag[]>();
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

type LoadPage = (page: number) => Promise<CatalogPage>;

export class CatalogPages {
  constructor(private readonly errorMessage = describeError) {}

  hits = $state.raw<CatalogHit[]>([]);
  loading = $state(false);
  hasMore = $state(false);
  error = $state("");
  private request?: LoadPage;
  private next = 0;

  protected start(request: LoadPage, delay = SEARCH_DELAY_MS) {
    // Drop the previous selection before the typing delay, even if the new search fails.
    this.request = request;
    this.hits = [];
    this.hasMore = false;
    this.loading = true;
    this.error = "";
    this.next = 0;
    // Let an already loaded page reach the list before the browser paints the placeholder.
    let timer: ReturnType<typeof setTimeout> | undefined;
    if (delay > 0) timer = setTimeout(() => void this.fetchPage(request, 0), delay);
    else void this.fetchPage(request, 0);
    return () => {
      clearTimeout(timer);
      if (this.request === request) this.request = undefined;
    };
  }

  more() {
    if (this.request && this.hasMore && !this.loading && !this.error) {
      return this.fetchPage(this.request, this.next);
    }
  }

  retry() {
    if (this.request && this.error && !this.loading) {
      return this.fetchPage(this.request, this.next);
    }
  }

  private async fetchPage(request: LoadPage, page: number) {
    this.loading = true;
    this.error = "";
    try {
      const result = await request(page);
      if (this.request !== request) return;
      const seen = new Set(this.hits.map(projectKey));
      const added = result.hits.filter((hit) => {
        const key = projectKey(hit);
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
      this.hits = [...this.hits, ...added];
      this.hasMore = result.hasMore;
      this.next = page + 1;
    } catch (error) {
      if (this.request === request) this.error = this.errorMessage(error);
    } finally {
      if (this.request === request) this.loading = false;
    }
  }
}

export class CatalogSearch extends CatalogPages {
  source = $state<Source>(savedSource());
  query = $state("");
  sort = $state<CatalogSort>("relevance");
  categories = $state.raw<CategoryTag[]>([]);
  categoriesFailed = $state(false);
  selected = $state<string[]>([]);
  private categoryRevision = 0;
  private lastQuery = "";

  constructor(private readonly previews = new CatalogPreviews()) {
    super();
  }

  loadCategories(kind: ContentKind) {
    this.selected = [];
    try {
      localStorage.setItem("catalog-source", this.source);
    } catch {
      // Remembering the source is optional.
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
      const tags = await this.previews.categories(`${source}:${kind}`, () =>
        api.catalogCategories(kind, source),
      );
      if (revision === this.categoryRevision) this.categories = tags;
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
    const typing = query !== "" && query !== this.lastQuery;
    this.lastQuery = query;
    return this.start(
      (page) => (page === 0 ? this.previews.firstPage(key, () => load(0)) : load(page)),
      typing ? SEARCH_DELAY_MS : 0,
    );
  }
}
