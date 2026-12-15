import { tick } from "svelte";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type Addon, type Engine, local, type Phase } from "#lib/local-servers.ts";
import { commandSuggestions } from "#lib/server-console.ts";

export class ServerDetails {
  phase = $state<Phase>("stopped");
  running = $derived(this.phase !== "stopped" && this.phase !== "failed");
  lines = $state.raw<string[]>([]);
  output = $state<HTMLTextAreaElement>();
  command = $state("");
  project = $state("");
  addons = $state.raw<Addon[]>([]);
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
  ) {}

  async load() {
    if (!this.id || this.disposed) return;
    await Promise.all([
      this.refresh(this.id),
      this.engine === "vanilla" ? undefined : this.loadAddons(this.id),
    ]);
  }

  dispose() {
    this.disposed = true;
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
    try {
      const items = await local.addons(id);
      if (!this.disposed && request === this.addonRequest) this.addons = items;
    } catch (err) {
      if (!this.disposed && request === this.addonRequest) this.error = serverError(err);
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

  installAddon() {
    const input = this.project;
    if (this.running || !input.trim()) return;
    return this.act(
      (id) => local.install(id, input.trim()),
      (id) => {
        if (this.project === input) this.project = "";
        return this.loadAddons(id);
      },
    );
  }

  toggleAddon(item: Addon) {
    if (this.running) return;
    return this.act(
      (id) => local.enable(id, item.name, !item.enabled),
      (id) => this.loadAddons(id),
    );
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
