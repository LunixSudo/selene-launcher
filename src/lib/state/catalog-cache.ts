import type { CatalogPage, CategoryTag } from "#lib/api.ts";

const RETURN_WINDOW_MS = 30_000;
const MAX_AGE_MS = 5 * 60_000;
const PREVIEW_LIMIT = 8;
export const MAX_SAVED_HITS = 120;

export type LoadPage = (page: number) => Promise<CatalogPage>;
type SavedList = CatalogPage & { next: number };
type PendingPage = { page: number; request: Promise<CatalogPage> };

type Preview = {
  request: Promise<CatalogPage>;
  first?: SavedList;
  scrolled?: SavedList;
  pending?: PendingPage;
};

class Recent<T extends { request: Promise<unknown> }> {
  private readonly entries = new Map<string, { started: number; expires: number; value: T }>();

  get(key: string) {
    const entry = this.entries.get(key);
    if (!entry) return;
    this.entries.delete(key);
    if (performance.now() >= entry.expires) return;
    this.entries.set(key, entry);
    return entry.value;
  }

  load(key: string, create: () => T) {
    const cached = this.get(key);
    if (cached) return cached;
    const value = create();
    const started = performance.now();
    this.entries.set(key, { started, expires: started + RETURN_WINDOW_MS, value });
    if (this.entries.size > PREVIEW_LIMIT) {
      const oldest = this.entries.keys().next();
      if (!oldest.done) this.entries.delete(oldest.value);
    }
    void value.request.catch(() => {
      if (this.entries.get(key)?.value === value) this.entries.delete(key);
    });
    return value;
  }

  keepForReturn(key: string, value: T) {
    const entry = this.entries.get(key);
    if (entry?.value !== value) return;
    entry.expires = Math.min(performance.now() + RETURN_WINDOW_MS, entry.started + MAX_AGE_MS);
  }

  clear() {
    this.entries.clear();
  }
}

// Share only public catalog results across pages. Keep file and install state in the current view.
const listings = new Recent<Preview>();
const categoryLists = new Recent<{ request: Promise<CategoryTag[]> }>();

export function clearCatalogCache() {
  listings.clear();
  categoryLists.clear();
}

export function categoryTags(key: string, load: () => Promise<CategoryTag[]>) {
  return categoryLists.load(key, () => ({ request: load() })).request;
}

export class CatalogRequest {
  private preview?: Preview;
  private nextPage?: PendingPage;
  readonly saved?: SavedList;

  constructor(
    private readonly key: string,
    private readonly load: LoadPage,
    restoreScroll: boolean,
  ) {
    this.preview = listings.get(key);
    const scrolled = restoreScroll ? this.preview?.scrolled : undefined;
    this.saved = scrolled ?? this.preview?.first;
  }

  get started() {
    return !!this.preview;
  }

  read(page: number) {
    if (page === 0) {
      this.preview = listings.load(this.key, () => ({ request: this.load(0) }));
      return this.preview.request;
    }
    if (this.preview?.pending?.page === page) {
      this.nextPage = this.preview.pending;
      this.preview.pending = undefined;
    } else {
      this.nextPage = { page, request: this.load(page) };
    }
    return this.nextPage.request;
  }

  rememberFirst(page: SavedList) {
    if (this.preview && page.hits.length <= MAX_SAVED_HITS) this.preview.first = page;
  }

  leave(list: SavedList | undefined, loading: boolean) {
    const { preview, nextPage } = this;
    if (!preview) return;
    if (preview.first) listings.keepForReturn(this.key, preview);
    if (list?.hits.length && list.hits.length <= MAX_SAVED_HITS) preview.scrolled = list;
    if (loading && nextPage) {
      preview.pending = nextPage;
      void nextPage.request.catch(() => {
        if (preview.pending === nextPage) preview.pending = undefined;
      });
    }
  }
}
