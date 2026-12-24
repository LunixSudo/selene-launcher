import type { Source } from "#lib/api.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type Engine, local } from "#lib/local-servers.ts";
import { CatalogPages } from "./catalog-search.svelte.ts";
import { catalogAvailable } from "./catalogs.svelte.ts";

export class ServerCatalog extends CatalogPages {
  opened = $state(false);
  preview = $state<"paper" | "fabric">("paper");
  source = $state<Source>("modrinth");
  query = $state("");
  installing = $state<string>();

  constructor() {
    super(serverError);
  }

  capture() {
    const { query, source, preview, position } = this;
    return { query, source, preview, top: position.top };
  }

  restore(view: ReturnType<ServerCatalog["capture"]>) {
    if (!catalogAvailable(view.source)) return;
    this.query = view.query;
    this.source = view.source;
    this.preview = view.preview;
    this.resume(view.query.trim(), view.top);
  }

  schedule(id: string, engine: Engine, version: string) {
    if (!this.opened) return;
    const source = this.source;
    const preview = engine === "vanilla" ? this.preview : undefined;
    const text = this.query.trim();
    return this.start(
      (page) => local.searchAddons(id, source, text, page, preview),
      this.queryDelay(text),
      JSON.stringify(["server", id, engine, version, source, text, preview]),
    );
  }
}
