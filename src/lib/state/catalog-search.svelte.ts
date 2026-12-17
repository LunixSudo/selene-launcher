import {
  api,
  type CatalogHit,
  type CatalogItem,
  type CatalogPage,
  type CatalogSort,
  type CategoryTag,
  type ContentKind,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

const SEARCH_DELAY_MS = 300;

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
  hits = $state.raw<CatalogHit[]>([]);
  loading = $state(false);
  hasMore = $state(false);
  error = $state("");
  private request?: LoadPage;
  private next = 0;

  protected start(request: LoadPage) {
    // Drop the previous selection before the typing delay, even if the new search fails.
    this.request = request;
    this.hits = [];
    this.hasMore = false;
    this.loading = true;
    this.error = "";
    this.next = 0;
    const timer = setTimeout(() => void this.fetchPage(request, 0), SEARCH_DELAY_MS);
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
      if (this.request === request) this.error = describeError(error);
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
  selected = $state<string[]>([]);

  loadCategories(kind: ContentKind) {
    const source = this.source;
    this.categories = [];
    this.selected = [];
    try {
      localStorage.setItem("catalog-source", source);
    } catch {
      // Remembering the source is optional.
    }
    let active = true;
    void api.catalogCategories(kind, source).then(
      (tags) => {
        if (active) this.categories = tags;
      },
      () => {
        // Category filters are optional when a source is unavailable.
      },
    );
    return () => {
      active = false;
    };
  }

  schedule(instanceId: string, kind: ContentKind) {
    const { source, query, sort } = this;
    const categories = [...this.selected];
    return this.start((page) =>
      api.searchCatalog(instanceId, kind, source, query, categories, sort, page),
    );
  }
}
