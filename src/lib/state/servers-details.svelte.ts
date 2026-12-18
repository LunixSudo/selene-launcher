import { tick } from "svelte";
import type { CatalogHit } from "#lib/api.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type Addon, type AddonMatch, type Engine, local, type Phase } from "#lib/local-servers.ts";
import { commandSuggestions } from "#lib/server-console.ts";
import { projectKey } from "./catalog-search.svelte.ts";
import { ServerCatalog } from "./server-catalog.svelte.ts";

type ServerTab = "console" | "addons" | "catalog" | "worlds" | "files" | "pack";

export class ServerDetails {
  phase = $state<Phase>("stopped");
  running = $derived(this.phase !== "stopped" && this.phase !== "failed");
  lines = $state.raw<string[]>([]);
  output = $state<HTMLTextAreaElement>();
  command = $state("");
  project = $state("");
  addons = $state.raw<Addon[]>([]);
  private activeTab = $state<ServerTab>("console");
  copied = $state(false);
  private copyTimer?: ReturnType<typeof setTimeout>;
  addonFilter = $state("");
  matches = $state.raw<AddonMatch[]>([]);
  byHash = $derived.by(() => {
    const map = new Map<string, AddonMatch>();
    for (const match of this.matches) {
      const known = map.get(match.sha1);
      if (!known || (!known.update && match.update)) map.set(match.sha1, match);
    }
    return map;
  });
  installed = $derived.by(() => {
    const projects = new Map<string, Set<string>>();
    for (const match of this.matches) {
      const keys = projects.get(match.sha1) ?? new Set<string>();
      keys.add(`${match.source}:${match.project}`);
      projects.set(match.sha1, keys);
    }
    const files = new Map<string, Addon[]>();
    for (const file of this.addons) {
      for (const key of projects.get(file.sha1) ?? []) {
        const group = files.get(key) ?? [];
        group.push(file);
        files.set(key, group);
      }
    }
    return files;
  });
  filtered = $derived.by(() => {
    const text = this.addonFilter.trim().toLowerCase();
    return !text
      ? this.addons
      : this.addons.filter(
          (file) =>
            file.name.toLowerCase().includes(text) ||
            this.byHash.get(file.sha1)?.title.toLowerCase().includes(text),
        );
  });
  updates = $derived(this.addons.filter((f) => f.enabled && this.byHash.get(f.sha1)?.update));
  updating = $state("");
  checking = $state(false);
  listError = $state("");
  checkError = $state("");
  removing = $state.raw<Addon>();
  removeOpen = $state(false);
  readonly catalog = new ServerCatalog();
  busy = $state(false);
  error = $state("");

  private disposed = false;
  private cursor = 0;
  private consoleRequest = 0;
  private addonRequest = 0;
  private pollTimer?: ReturnType<typeof setTimeout>;
  private suggestions: string[] = [];
  private previousCompletion = "";

  constructor(
    private readonly id?: string,
    private readonly engine?: Engine,
    readonly version?: string,
  ) {}

  get tab() {
    return this.activeTab;
  }

  set tab(tab: ServerTab) {
    this.activeTab = tab;
    // The catalog owns its search and scroll position until we leave this server.
    if (tab === "catalog") this.catalog.opened = true;
  }

  async load() {
    if (!this.id || this.disposed) return;
    await Promise.all([
      this.refresh(this.id),
      this.engine === "vanilla" ? undefined : this.loadAddons(this.id),
    ]);
  }

  dispose() {
    this.disposed = true;
    clearTimeout(this.copyTimer);
    clearTimeout(this.pollTimer);
  }

  private async refresh(id: string) {
    clearTimeout(this.pollTimer);
    // A poll and a command refresh can start at the same cursor.
    const request = ++this.consoleRequest;
    try {
      const result = await local.console(id, this.cursor);
      if (this.disposed || request !== this.consoleRequest) return;
      this.cursor = result.end;
      this.phase = result.phase;
      if (result.lines.length) {
        const output = this.output;
        const pinned = !output || output.scrollHeight - output.scrollTop - output.clientHeight < 24;
        this.lines = [...this.lines, ...result.lines].slice(-500);
        if (pinned) {
          await tick();
          if (this.disposed || request !== this.consoleRequest) return;
          if (this.output) this.output.scrollTop = this.output.scrollHeight;
        }
      }
      if (this.running) this.pollTimer = setTimeout(() => void this.refresh(id), 1000);
    } catch (err) {
      if (!this.disposed && request === this.consoleRequest) this.error = serverError(err);
    }
  }

  private async loadAddons(id: string) {
    const request = ++this.addonRequest;
    const previous = this.addons;
    this.listError = "";
    this.checkError = "";
    this.checking = true;
    try {
      const items = await local.addons(id);
      if (this.disposed || request !== this.addonRequest) return;
      if (this.addons !== previous) {
        this.checking = false;
        return;
      }
      const active = new Set(items.map((item) => item.sha1));
      this.addons = items;
      this.matches = this.matches.filter((m) => active.has(m.sha1));
      if (items.length) void this.identify(id, items, request);
    } catch (err) {
      if (!this.disposed && request === this.addonRequest) this.listError = serverError(err);
    } finally {
      if (request === this.addonRequest && (this.listError || !this.addons.length))
        this.checking = false;
    }
  }

  private async identify(id: string, items: Addon[], request: number) {
    try {
      const report = await local.inspect(id, items);
      if (this.disposed || request !== this.addonRequest) return;
      // The exact JAR returned by an install stays manageable even if a catalog is offline.
      const current = new Set(report.matches.map((m) => `${m.source}:${m.sha1}`));
      const retained = this.matches
        .filter((m) => !current.has(`${m.source}:${m.sha1}`))
        .map((m) => ({ ...m, update: null }));
      this.matches = [...report.matches, ...retained];
      if (report.failed.length)
        this.checkError = report.failed
          .map((source) => (source === "modrinth" ? "Modrinth" : "CurseForge"))
          .join(", ");
    } catch (err) {
      if (!this.disposed && request === this.addonRequest) this.checkError = serverError(err);
    } finally {
      if (request === this.addonRequest) this.checking = false;
    }
  }

  refreshAddons() {
    if (!this.id || this.disposed || this.engine === "vanilla") return;
    return this.loadAddons(this.id);
  }

  askRemove(file: Addon) {
    if (!this.canChange(file)) return;
    this.removing = file;
    this.removeOpen = true;
  }

  async removeAddon() {
    const file = this.removing;
    if (!this.removeOpen || !file || !this.canChange(file)) return;
    await this.act(
      (id) => local.removeAddon(id, file),
      (id) => this.loadAddons(id),
    );
  }

  updateAddons(files: Addon[]) {
    if (
      this.checking ||
      !files.length ||
      !files.every((file) => this.canChange(file) && file.enabled)
    )
      return;
    const matches = this.byHash;
    return this.act(async (id) => {
      try {
        for (const file of files) {
          const match = matches.get(file.sha1);
          if (!match?.update) continue;
          this.updating = file.name;
          const sha1 = await local.updateAddon(id, file, match);
          if (this.disposed) return;
          this.matches = [
            ...this.matches,
            { ...match, sha1, version: match.update.label, update: null },
          ];
        }
      } finally {
        this.updating = "";
        if (!this.disposed) await this.loadAddons(id);
      }
    });
  }

  private canChange(file: Addon) {
    return !this.running && !this.busy && !this.listError && this.addons.includes(file);
  }

  async copyAddress(port: number) {
    try {
      await navigator.clipboard.writeText(`127.0.0.1:${port}`);
      if (this.disposed) return;
      this.copied = true;
      clearTimeout(this.copyTimer);
      this.copyTimer = setTimeout(() => {
        this.copied = false;
      }, 1600);
    } catch (err) {
      this.error = serverError(err);
    }
  }

  private async act(
    action: (id: string) => Promise<void>,
    applied?: (id: string) => void | Promise<void>,
  ) {
    if (!this.id || this.busy || this.disposed) return;
    this.busy = true;
    this.error = "";
    try {
      await action(this.id);
      if (this.disposed) return;
      await Promise.all([applied?.(this.id), this.refresh(this.id)]);
    } catch (err) {
      if (!this.disposed) this.error = serverError(err);
    } finally {
      if (!this.disposed) this.busy = false;
    }
  }

  start() {
    return this.act(local.start, () => {
      this.cursor = 0;
      this.lines = [];
    });
  }

  stop() {
    return this.act((id) => local.command(id, "stop"));
  }

  sendCommand() {
    const input = this.command;
    const text = input.trim().replace(/^\//, "");
    if (!text || !this.running || this.phase === "stopping") return;
    return this.act(
      (id) => local.command(id, text),
      () => {
        if (this.command === input) this.command = "";
      },
    );
  }

  installAddon(hit?: CatalogHit) {
    if (this.engine === "vanilla") return;
    const input = this.project;
    const project = hit?.id ?? input.trim();
    if (this.running || !project || this.busy || this.disposed || !this.id) return;
    const key = hit && projectKey(hit);
    if (
      hit &&
      (!this.catalog.hits.includes(hit) ||
        this.installed.has(projectKey(hit)) ||
        this.listError ||
        this.checking)
    )
      return;
    this.catalog.installing = key;
    return this.act(async (id) => {
      const sha1 = await local.install(id, project, hit?.source);
      if (this.disposed) return;
      if (hit) {
        this.matches = [
          ...this.matches,
          {
            sha1,
            source: hit.source,
            project,
            title: hit.title,
            iconUrl: hit.iconUrl,
            version: "",
            update: null,
          },
        ];
      } else if (this.project === input) this.project = "";
      await this.loadAddons(id);
    }).finally(() => {
      this.catalog.installing = undefined;
    });
  }

  toggleAddon(item: Addon) {
    if (!this.id || this.disposed || !this.canChange(item)) return;
    const previous = this.addons;
    const toggled = { ...item, enabled: !item.enabled };
    const next = previous.map((file) => (file === item ? toggled : file));
    this.addons = next;
    return this.act(async (id) => {
      try {
        await local.enable(id, item, toggled.enabled);
      } catch (error) {
        if (!this.disposed && this.addons === next) this.addons = previous;
        throw error;
      }
    });
  }

  async openFolder(id: string) {
    try {
      await local.folder(id);
    } catch (err) {
      if (!this.disposed) this.error = serverError(err);
    }
  }

  complete(event: KeyboardEvent) {
    if (event.key !== "Tab" || event.shiftKey) return;
    if (this.command !== this.previousCompletion) {
      this.suggestions = commandSuggestions(this.command, this.lines);
    }
    const next = this.suggestions.shift();
    if (next) {
      event.preventDefault();
      this.command = this.previousCompletion = next;
    } else {
      this.previousCompletion = "";
    }
  }
}
