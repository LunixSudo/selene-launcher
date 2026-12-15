import {
  api,
  type CatalogHit,
  type CatalogItem,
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

interface Request {
  instanceId: string;
  kind: ContentKind;
  source: Source;
  text: string;
  categories: string[];
  sort: CatalogSort;
}

export class CatalogSearch {
  source = $state<Source>(savedSource());
  query = $state("");
  sort = $state<CatalogSort>("relevance");
  categories = $state.raw<CategoryTag[]>([]);
  selected = $state<string[]>([]);
  hits = $state.raw<CatalogHit[]>([]);
  loading = $state(false);
  hasMore = $state(false);
  error = $state("");
  private request?: Request;
  private page = 0;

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
    const request = {
      instanceId,
      kind,
      source: this.source,
      text: this.query,
      sort: this.sort,
      categories: [...this.selected],
    };
    // Invalidate old results immediately, including the debounce interval.
    this.request = request;
    this.hits = [];
    this.hasMore = false;
    this.loading = true;
    this.error = "";
    const timer = setTimeout(() => void this.fetchPage(request, 0), SEARCH_DELAY_MS);
    return () => {
      clearTimeout(timer);
      if (this.request === request) this.request = undefined;
    };
  }

  more() {
    if (this.request && this.hasMore && !this.loading) {
      return this.fetchPage(this.request, this.page + 1);
    }
  }

  private async fetchPage(request: Request, page: number) {
    this.loading = true;
    this.error = "";
    try {
      const result = await api.searchCatalog(
        request.instanceId,
        request.kind,
        request.source,
        request.text,
        request.categories,
        request.sort,
        page,
      );
      if (this.request !== request) return;
      if (page === 0) this.hits = result.hits;
      else {
        // A project published between requests can shift a result onto both pages.
        const seen = new Set(this.hits.map(projectKey));
        this.hits = [...this.hits, ...result.hits.filter((hit) => !seen.has(projectKey(hit)))];
      }
      this.hasMore = result.hasMore;
      this.page = page;
    } catch (error) {
      if (this.request === request) this.error = describeError(error);
    } finally {
      if (this.request === request) this.loading = false;
    }
  }
}
