import { serverError } from "#lib/i18n/local-servers.ts";
import { type Engine, type LocalServer, local } from "#lib/local-servers.ts";
import { goto } from "$app/navigation";
import { catalogs } from "./catalog-sessions.svelte.ts";
import { clearServerEditorState } from "./server-editor.svelte.ts";
import { reloadServers, removeServer } from "./server-library.svelte.ts";
import { ServerDetails } from "./servers-details.svelte.ts";
import { ServerForm } from "./servers-form.svelte.ts";

export class ServersPage {
  readonly form = new ServerForm();
  details = $state.raw(new ServerDetails());
  libraryError = $state("");
  loading = $state(true);
  removal = $state.raw<LocalServer>();
  removalOpen = $state(false);
  removalName = $state("");
  removalStatus = $state<"checking" | "ready" | "blocked">("checking");
  removalError = $state("");
  removing = $state(false);
  busy = $derived(this.details.busy || this.removing || this.form.saving);
  canRemove = $derived(
    this.removalStatus === "ready" && this.removalName === this.removal?.name && !this.busy,
  );

  private requested: string | null = null;
  private libraryRequest = 0;
  private removalRequest = 0;
  private disposed = false;

  select(requested: string | null, id?: string, engine?: Engine, version?: string, build?: string) {
    const sameServer = this.requested === requested;
    const tab = this.details.tab;
    if (this.requested !== requested) {
      this.requested = requested;
      this.form.close();
      this.removalRequest++;
      this.removalOpen = false;
      this.removing = false;
    }
    // Reopening the same server must not reuse responses from its previous view.
    catalogs.release(this.details);
    this.details =
      id && engine && version && build !== undefined
        ? catalogs.server({ id, engine, version, build })
        : new ServerDetails(id, engine, version, build);
    if (sameServer) this.details.tab = tab;
    if (this.details.installs.active) {
      this.details.output.show(this.details.tab === "console");
      return Promise.resolve();
    }
    return this.details.load();
  }

  dispose() {
    this.disposed = true;
    this.libraryRequest++;
    this.removalRequest++;
    catalogs.release(this.details);
    this.form.dispose();
  }

  async loadLibrary() {
    const request = ++this.libraryRequest;
    this.loading = true;
    this.libraryError = "";
    try {
      await reloadServers();
    } catch (err) {
      if (request === this.libraryRequest) this.libraryError = serverError(err);
    } finally {
      if (request === this.libraryRequest) this.loading = false;
    }
  }

  async confirmRemoval(item: LocalServer) {
    if (this.busy) return;
    const request = ++this.removalRequest;
    this.removal = item;
    this.removalName = "";
    this.removalError = "";
    this.removalStatus = "checking";
    this.removalOpen = true;
    try {
      const state = await local.console(item.id, Number.MAX_SAFE_INTEGER);
      if (request !== this.removalRequest || !this.removalOpen) return;
      if (state.phase === "stopped" || state.phase === "failed") {
        this.removalStatus = "ready";
      } else {
        this.removalStatus = "blocked";
        this.removalError = serverError("stopFirst");
      }
    } catch (err) {
      if (request === this.removalRequest && this.removalOpen) {
        this.removalStatus = "blocked";
        this.removalError = serverError(err);
      }
    }
  }

  async trashServer() {
    const target = this.removal;
    if (!target || !this.removalOpen || !this.canRemove) return;
    const request = this.removalRequest;
    this.removing = true;
    this.removalError = "";
    try {
      await removeServer(target.id);
    } catch (err) {
      if (request === this.removalRequest) this.removalError = serverError(err);
      return;
    } finally {
      if (request === this.removalRequest) this.removing = false;
    }
    if (request === this.removalRequest) {
      this.removalOpen = false;
      if (this.requested === target.id) {
        try {
          await goto("/servers", { replaceState: true });
        } catch (err) {
          if (request === this.removalRequest) this.libraryError = serverError(err);
        }
      }
    }
    // Removal succeeded. Clear the drafts even if the user has left the page.
    try {
      await clearServerEditorState(target.id);
    } catch (err) {
      if (!this.disposed && !this.requested) this.libraryError = serverError(err);
    }
  }
}
