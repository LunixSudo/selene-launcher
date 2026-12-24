import type { CommandHelp } from "#lib/minecraft/commands.ts";
import {
  automaticPaper,
  rememberAutomaticPaper,
  remoteCommand,
  serverOptions,
} from "#lib/server-suggestions.ts";
import type { ServerOutput } from "./server-output.svelte.ts";

interface Query {
  id: string;
  session: number;
  text: string;
  caret: number;
  valid?: () => boolean;
}

interface Source {
  readonly id?: string;
  output: Pick<ServerOutput, "completionSession" | "suggest">;
}

type Status = "paperLoading" | "paperEmpty" | "paperFailed" | "paperLimit";

export class PaperSuggestions {
  private query = $state.raw<Query>();
  private matches = $state.raw<CommandHelp>();
  private message = $state<Status>();
  private timer?: ReturnType<typeof setTimeout>;
  private inFlight?: Promise<void>;
  private manual = $state(false);
  private id = $derived.by(() => this.source().id);

  session = $derived.by(() => this.source().output.completionSession);
  automatic = $derived(automaticPaper(this.id));
  active = $derived(
    this.query !== undefined && this.query.id === this.id && this.query.session === this.session,
  );
  pending = $derived(this.active && this.manual);
  status = $derived(this.active ? this.message : undefined);
  help = $derived(this.active ? this.matches : undefined);

  constructor(private readonly source: () => Source) {}

  setAutomatic(enabled: boolean) {
    this.clear();
    if (!this.id) return false;
    const saved = rememberAutomaticPaper(this.id, enabled);
    this.automatic = enabled && saved;
    return saved;
  }

  clear() {
    clearTimeout(this.timer);
    this.query = undefined;
    this.matches = undefined;
    this.message = undefined;
    this.manual = false;
  }

  request(text: string, caret: number, valid?: () => boolean) {
    const { id, session } = this;
    if (!id || session === undefined || this.pending || (valid && !this.automatic)) return;
    this.clear();
    const prefix = remoteCommand(text, caret);
    if (valid && !prefix) return;
    const query = { id, session, text, caret, valid };
    this.query = query;
    if (prefix === undefined) {
      this.message = "paperLimit";
      return;
    }
    if (valid) {
      this.timer = setTimeout(() => void this.ask(query, prefix), 240);
    } else {
      this.manual = true;
      this.timer = setTimeout(() => {
        if (this.query === query) this.message = "paperLoading";
      }, 140);
      void this.ask(query, prefix);
    }
  }

  private current(query: Query) {
    return (
      this.query === query &&
      this.active &&
      (!query.valid || (this.automatic && automaticPaper(query.id) && query.valid()))
    );
  }

  private async ask(query: Query, prefix: string) {
    // At most one request on the wire. Retain only the latest draft while waiting.
    if (this.inFlight) await this.inFlight;
    if (!this.current(query)) {
      if (this.query === query) this.clear();
      return;
    }
    const work = this.fetch(query, prefix);
    this.inFlight = work;
    await work;
    if (this.inFlight === work) this.inFlight = undefined;
  }

  private async fetch(query: Query, prefix: string) {
    try {
      const labels = await this.source().output.suggest(query.session, prefix);
      if (!this.current(query) || !labels) {
        if (this.query === query) this.clear();
        return;
      }
      const result = serverOptions(query.text, query.caret, labels);
      if (result.options.length) {
        this.message = undefined;
        this.matches = result;
      } else if (!query.valid) this.message = "paperEmpty";
    } catch {
      if (this.current(query) && !query.valid) this.message = "paperFailed";
    } finally {
      if (this.query === query) {
        clearTimeout(this.timer);
        this.manual = false;
        if (!this.matches && !this.message) this.clear();
      }
    }
  }
}
