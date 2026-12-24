import { tick } from "svelte";
import { serverError } from "#lib/i18n/local-servers.ts";
import {
  local,
  type Phase,
  type ServerHelp,
  type ServerUpdate,
  type Snapshot,
} from "#lib/local-servers.ts";
import { retainedLines } from "#lib/log.ts";

export class ServerOutput {
  phase = $state<Phase>();
  running = $derived(!!this.phase && this.phase !== "stopped" && this.phase !== "failed");
  lines = $state.raw<string[]>([]);
  players = $state.raw<string[]>([]);
  commandHelp = $state.raw<ServerHelp>();
  completionSession = $state<number>();
  element = $state<HTMLTextAreaElement>();
  height = $state(0);
  error = $state("");

  private id?: string;
  private visible = true;
  private cursor = 0;
  private request = 0;
  private reading = false;
  private pending?: ServerUpdate;
  private timer?: ReturnType<typeof setTimeout>;
  private unsubscribe?: () => void;

  async connect(id: string) {
    this.id = id;
    try {
      const stop = await local.observeConsole(this.changed);
      if (!this.id) {
        stop();
        return;
      }
      this.unsubscribe = stop;
    } catch {
      // Poll while the native event channel is unavailable.
    }
    await this.refresh();
  }

  dispose() {
    this.id = undefined;
    this.completionSession = undefined;
    this.request++;
    clearTimeout(this.timer);
    this.unsubscribe?.();
    this.unsubscribe = undefined;
  }

  started() {
    this.phase = "starting";
    this.cursor = 0;
    this.lines = [];
    this.players = [];
    this.commandHelp = undefined;
    this.completionSession = undefined;
  }

  async suggest(session: number, prefix: string) {
    if (!this.id || session !== this.completionSession || !this.visible) return;
    const labels = await local.suggest(this.id, session, prefix);
    return this.visible && session === this.completionSession ? labels : undefined;
  }

  show(visible: boolean) {
    if (this.visible === visible) return;
    this.visible = visible;
    if (visible && this.id) void this.refresh(true);
  }

  private changed = (event: ServerUpdate) => {
    if (event.id !== this.id) return;
    if (this.reading) {
      this.pending = event;
    } else if (
      event.phase !== this.phase ||
      (event.completionSession ?? undefined) !== this.completionSession ||
      (this.visible && event.end > this.cursor)
    ) {
      void this.refresh();
    }
  };

  private async append(snapshot: Snapshot, reveal: boolean) {
    const request = this.request;
    const element = this.element;
    const top = element?.scrollTop ?? 0;
    const follow = reveal || !element || element.scrollHeight - top - element.clientHeight < 24;
    if (snapshot.end !== this.cursor) {
      this.lines = retainedLines(this.lines, this.cursor, snapshot).concat(snapshot.lines);
      this.cursor = snapshot.end;
    }
    await tick();
    if (request === this.request && this.element) {
      this.element.scrollTop = follow ? this.element.scrollHeight : top;
    }
  }

  async refresh(reveal = false) {
    if (!this.id) return;
    clearTimeout(this.timer);
    const request = ++this.request;
    this.reading = true;
    this.pending = undefined;
    const visible = this.visible;
    try {
      const result = await local.console(this.id, visible ? this.cursor : Number.MAX_SAFE_INTEGER);
      if (request !== this.request) return;
      this.error = "";
      this.phase = result.phase;
      this.completionSession =
        result.phase === "running" ? (result.completionSession ?? undefined) : undefined;
      if (!this.running) {
        this.players = [];
        this.commandHelp = undefined;
      } else {
        if (result.players) this.players = result.players;
        const help = result.commandHelp;
        if (help) this.commandHelp = Object.keys(help).length ? help : undefined;
      }
      if (visible && this.visible && (reveal || result.end !== this.cursor)) {
        await this.append(result, reveal);
      }
    } catch (error) {
      if (request !== this.request) return;
      this.error = serverError(error);
    }
    if (request !== this.request) return;
    this.reading = false;
    if (this.running || this.error) {
      const interval = this.error ? 3000 : this.unsubscribe ? 30000 : 1000;
      this.timer = setTimeout(() => void this.refresh(), interval);
    }
    if (this.pending && !this.error) this.changed(this.pending);
  }
}
