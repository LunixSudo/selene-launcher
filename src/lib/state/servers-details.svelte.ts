import type { CatalogHit, CatalogItem, InstallPreview } from "#lib/api.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import {
  type Addon,
  type AddonMatch,
  type DeclaredCommand,
  type Engine,
  local,
  type SuggestionAction,
  type SuggestionBuild,
  supportsPlugins,
} from "#lib/local-servers.ts";
import { CommandHistory, commandText } from "#lib/server-console.ts";
import { pendingPaper, savePendingPaper } from "#lib/server-suggestions.ts";
import { CatalogQueue } from "./catalog-queue.svelte.ts";
import { projectKey } from "./catalog-search.svelte.ts";
import { PaperSuggestions } from "./paper-suggestions.svelte.ts";
import { ServerCatalog } from "./server-catalog.svelte.ts";
import { ServerOutput } from "./server-output.svelte.ts";

type ServerTab = "console" | "addons" | "catalog" | "worlds" | "files" | "pack";

export class ServerDetails {
  readonly output = new ServerOutput();
  listError = $state("");
  readonly paper = new PaperSuggestions(() => this);
  private readonly paperTarget?: SuggestionBuild;
  private paperSupported = $state(false);
  private paperLoaded = $state(false);
  paperScheduled = $state<SuggestionAction>();
  paperIssue = $state<"paperSetupFailed" | "paperSaveFailed">();
  paperReady = $derived(
    this.paper.session !== undefined ||
      (this.paperSupported && this.paperLoaded && !this.listError),
  );
  paperAction = $derived.by(() => {
    if (this.paper.session !== undefined || !this.paperReady) return;
    const plugin = this.addons.find((file) => file.name === "SeleneCompletions.jar");
    if (!plugin) return "install" as const;
    return plugin.enabled ? undefined : ("enable" as const);
  });

  private async loadSupport() {
    const target = this.paperTarget;
    if (!target) return;
    const builds = await local.paperBuilds(true).catch(() => []);
    if (!this.disposed) {
      this.paperSupported = builds.some(
        ([engine, version, build]) =>
          engine === target[0] && version === target[1] && build === target[2],
      );
    }
  }

  setPaperAutomatic(enabled: boolean) {
    if (this.disposed || !this.id || (enabled && (!this.paperReady || this.paperAction))) return;
    const cancelled = !this.paperScheduled || savePendingPaper(this.id);
    this.paperScheduled = undefined;
    this.paperIssue = this.paper.setAutomatic(enabled) && cancelled ? undefined : "paperSaveFailed";
  }

  confirmPaper(action: SuggestionAction, defer: boolean) {
    if (
      !this.id ||
      !this.paperTarget ||
      this.disposed ||
      this.busy ||
      action !== this.paperAction ||
      this.running !== defer
    )
      return;
    this.paperIssue = undefined;
    if (defer) {
      if (savePendingPaper(this.id, this.paperTarget, action)) this.paperScheduled = action;
      else this.paperIssue = "paperSaveFailed";
      return;
    }
    return this.act((id) => this.preparePaper(id, action, "wait"));
  }

  private async preparePaper(id: string, action: SuggestionAction, refresh: "wait" | "background") {
    if (!this.paperTarget) return;
    this.paperIssue = undefined;
    try {
      await local.installPaper(id, this.paperTarget, action);
      if (!this.paper.setAutomatic(true)) this.paperIssue = "paperSaveFailed";
      if (!this.disposed) {
        const updated = this.loadAddons(id);
        if (refresh === "wait") await updated;
      }
    } catch {
      // The optional plugin must never prevent an otherwise valid server start.
      this.paperIssue = "paperSetupFailed";
    }
  }

  running = $derived(this.output.running);
  command = $state("");
  readonly history = new CommandHistory();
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
  checkError = $state("");
  removing = $state.raw<Addon>();
  removeOpen = $state(false);
  readonly catalog = new ServerCatalog();
  private acting = $state(false);
  private actionError = $state("");
  readonly installs = new CatalogQueue({
    server: true,
    drained: () => {
      const inspect = this.deferredCheck;
      this.deferredCheck = undefined;
      inspect?.();
    },
    writable: () => this.canQueueAddon,
    eligible: (project) => !this.installed.has(projectKey(project)),
    reconnect: async () => {
      this.actionError = "";
      if (this.id && !this.disposed) await this.loadAddons(this.id, true);
    },
    present: async (project, _kind, approved) => {
      const file = approved.find((item) => projectKey(item) === projectKey(project));
      return !!file && this.addons.some((addon) => addon.sha1 === file.sha1);
    },
    check: (project, _kind, queued) =>
      local.previewAddon(this.id ?? "", project, queued ? this.addons : null),
    write: (project, _kind, ticket, plan) => this.installPlanned(project, ticket, plan),
    failed: (title, error) => {
      this.actionError = `${title} · ${serverError(error)}`;
    },
  });
  busy = $derived.by(
    () => this.acting || this.installs.active || (!!this.id && !this.output.phase),
  );
  error = $derived(this.actionError || this.output.error);

  private disposed = false;
  private addonRequest = 0;
  private deferredCheck?: () => void;
  private commands?: Promise<DeclaredCommand[] | undefined>;

  constructor(
    readonly id?: string,
    private readonly engine?: Engine,
    readonly version?: string,
    build?: string,
    private readonly waitingForQueue: () => boolean = () => false,
  ) {
    if (id && engine && supportsPlugins(engine) && version && build) {
      this.paperTarget = [engine, version, build];
      this.paperScheduled = pendingPaper(id, this.paperTarget);
    }
  }

  get tab() {
    return this.activeTab;
  }

  set tab(tab: ServerTab) {
    this.activeTab = tab;
    this.output.show(tab === "console");
    // The catalog owns its search and scroll position until we leave this server.
    if (tab === "catalog") this.catalog.opened = true;
  }

  capture() {
    return { id: this.id, tab: this.tab, catalog: this.catalog.capture() };
  }

  restore(view: ReturnType<ServerDetails["capture"]>) {
    if (!this.id || view.id !== this.id) return;
    this.catalog.restore(view.catalog);
    this.tab = view.tab;
  }

  private loading?: Promise<void>;

  load(waitForMatches = false) {
    this.loading ??= this.loadDetails(waitForMatches).finally(() => {
      this.loading = undefined;
    });
    return this.loading;
  }

  private async loadDetails(waitForMatches: boolean) {
    if (!this.id || this.disposed) return;
    await Promise.all([
      this.output.phase ? this.output.refresh() : this.output.connect(this.id),
      this.loadSupport(),
      this.engine === "vanilla" ? undefined : this.loadAddons(this.id, waitForMatches),
    ]);
  }

  dispose() {
    this.disposed = true;
    this.installs.dispose();
    clearTimeout(this.copyTimer);
    this.paper.clear();
    this.output.dispose();
  }

  private async loadAddons(
    id: string,
    waitForMatches = false,
    installedFrom?: CatalogItem["source"],
  ) {
    this.deferredCheck = undefined;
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
      this.paperLoaded = true;
      this.matches = this.matches
        .filter((m) => active.has(m.sha1))
        .map((m) => (m.update ? { ...m, update: null } : m));
      if (items.length) {
        // A successful plan identifies its exact files. Check for remote updates
        // once per burst, unless a new unknown file or another provider needs a
        // full lookup before the next selection can safely be skipped.
        if (
          installedFrom &&
          this.installs.size > 1 &&
          this.installs.snapshot().every(({ source }) => source === installedFrom)
        ) {
          const known = new Set(
            this.matches.filter((m) => m.source === installedFrom).map((m) => m.sha1),
          );
          if (items.every((item) => known.has(item.sha1))) {
            this.checking = false;
            this.deferredCheck = () => {
              if (this.disposed || request !== this.addonRequest) return;
              this.checking = true;
              void this.identify(id, items, request);
            };
            return;
          }
        }
        const matches = this.identify(id, items, request);
        if (waitForMatches) await matches;
      }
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
      const retained = this.matches.filter((m) => !current.has(`${m.source}:${m.sha1}`));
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
    if (!this.id || this.disposed || this.busy || this.engine === "vanilla") return;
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
      (id) => {
        if (file.name === "SeleneCompletions.jar") this.setPaperAutomatic(false);
        return this.loadAddons(id);
      },
    );
  }

  updateAddons(files: Addon[]) {
    const matches = this.byHash;
    if (
      this.checking ||
      !files.length ||
      !files.every((file) => this.canChange(file) && file.enabled && matches.get(file.sha1)?.update)
    )
      return;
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
      if (!this.disposed) this.actionError = serverError(err);
    }
  }

  private async act(
    action: (id: string) => Promise<void>,
    applied?: (id: string) => void | Promise<void>,
  ) {
    if (!this.id || this.busy || this.disposed) return;
    this.acting = true;
    this.actionError = "";
    try {
      await action(this.id);
      if (this.disposed) return;
      await Promise.all([applied?.(this.id), this.output.refresh()]);
    } catch (err) {
      if (!this.disposed) this.actionError = serverError(err);
    } finally {
      if (!this.disposed) this.acting = false;
    }
  }

  declaredCommands() {
    if (!this.id || !this.engine || !supportsPlugins(this.engine) || !this.running) return;
    if (this.commands) return this.commands;
    const request = local.commands(this.id).catch(() => {
      if (this.commands === request) this.commands = undefined;
      return undefined;
    });
    this.commands = request;
    return request;
  }

  commandResources() {
    if (!this.id || this.output.phase !== "running") return;
    return local.resources(this.id);
  }

  start() {
    if (this.running) return;
    this.commands = undefined;
    return this.act(
      async (id) => {
        const queued = this.paperScheduled;
        if (queued && this.paperTarget) {
          const current = pendingPaper(id, this.paperTarget);
          this.paperScheduled = undefined;
          if (current === queued && savePendingPaper(id)) {
            // Starting the server only needs the confirmed file, not a rescan of every plugin.
            await this.preparePaper(id, queued, "background");
          } else this.paperIssue = "paperSaveFailed";
        }
        await local.start(id);
      },
      () => this.output.started(),
    );
  }

  stop() {
    if (!this.running || this.output.phase === "stopping") return;
    return this.act((id) => local.command(id, "stop"));
  }

  sendCommand() {
    const input = this.command;
    const text = commandText(input);
    if (!text || !this.running || this.output.phase === "stopping") return;
    return this.act(
      (id) => local.command(id, text),
      () => {
        this.history.remember(input);
        if (this.command === input) this.command = "";
      },
    );
  }

  get canQueueAddon() {
    return !this.waitingForQueue() && this.canRestoreQueue;
  }

  get canRestoreQueue(): boolean {
    return (
      !!this.id &&
      !!this.engine &&
      this.engine !== "vanilla" &&
      !this.running &&
      !this.disposed &&
      !this.listError &&
      !this.acting &&
      !!this.output.phase &&
      (this.installs.active || !this.checking)
    );
  }

  installAddon(hit?: CatalogHit) {
    if (this.engine === "vanilla" || this.running || this.disposed || !this.id) return;
    if (hit) {
      if (
        !this.canQueueAddon ||
        !hit.id ||
        !this.catalog.hits.includes(hit) ||
        this.installed.has(projectKey(hit))
      )
        return;
      if (!this.installs.active) this.actionError = "";
      return this.installs.requestInstall(hit, "mod");
    }
    const input = this.project;
    const project = input.trim();
    if (!project || this.busy) return;
    return this.act(async (id) => {
      await local.install(id, project, undefined);
      if (this.disposed) return;
      if (this.project === input) this.project = "";
      await this.loadAddons(id);
    });
  }

  private async installPlanned(project: CatalogItem, ticket: number, plan: InstallPreview) {
    const id = this.id;
    if (!id) return false;
    let expired = false;
    let installedFrom: CatalogItem["source"] | undefined;
    try {
      const sha1 = await local.install(id, project.id, project.source, ticket);
      if (sha1 === null) {
        expired = true;
        return false;
      }
      if (this.disposed) return true;
      installedFrom = project.source;
      // Keep the approved dependencies identifiable even if a provider is offline on refresh.
      this.matches = [
        ...this.matches,
        ...plan.mods.map((file) => ({
          sha1: file.requested ? sha1 : file.sha1,
          source: file.project.source,
          project: file.project.id,
          title: file.title,
          iconUrl: null,
          version: "",
          update: null,
        })),
      ];
      return true;
    } finally {
      if (!this.disposed && !expired) await this.loadAddons(id, true, installedFrom);
    }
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
        if (!toggled.enabled && item.name === "SeleneCompletions.jar")
          this.setPaperAutomatic(false);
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
      if (!this.disposed) this.actionError = serverError(err);
    }
  }
}
