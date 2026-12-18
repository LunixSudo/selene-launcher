import type { Source } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import { local } from "#lib/local-servers.ts";
import { CatalogPages } from "./catalog-search.svelte.ts";

export class ServerCatalog extends CatalogPages {
  opened = $state(false);
  preview = $state<"paper" | "fabric">("paper");
  source = $state<Source>("modrinth");
  query = $state("");
  installing = $state<string>();
  private previous = "";

  constructor() {
    super((error) => serverError(error, describeError));
  }

  schedule(id: string, vanilla = false) {
    if (!this.opened) return;
    const source = this.source;
    const preview = vanilla ? this.preview : undefined;
    const text = this.query.trim();
    const typing = text !== "" && text !== this.previous;
    this.previous = text;
    return this.start(
      (page) => local.searchAddons(id, source, text, page, preview),
      typing ? 300 : 0,
    );
  }
}
