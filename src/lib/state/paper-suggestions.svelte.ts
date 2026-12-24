import type { CommandHelp } from "#lib/minecraft/commands.ts";
import { remoteCommand, serverOptions } from "#lib/server-suggestions.ts";
import type { ServerOutput } from "./server-output.svelte.ts";

interface Query {
  session: number;
  text: string;
  caret: number;
}

type Status = "paperLoading" | "paperEmpty" | "paperFailed" | "paperLimit";

export class PaperSuggestions {
  private query = $state.raw<Query>();
  private matches = $state.raw<CommandHelp>();
  private message = $state<Status>();
  private loading = $state(false);
  private permitted?: number;

  session = $derived.by(() => this.output().completionSession);
  private current = $derived(this.query !== undefined && this.query.session === this.session);
  pending = $derived(this.current && this.loading);
  status = $derived(this.current ? this.message : undefined);
  help = $derived(this.current ? this.matches : undefined);
  private invitation = $state.raw<Query>();

  constructor(private readonly output: () => ServerOutput) {}

  get asking() {
    return this.invitation !== undefined && this.invitation.session === this.session;
  }

  set asking(value: boolean) {
    if (!value) this.invitation = undefined;
  }

  clear() {
    this.query = undefined;
    this.matches = undefined;
    this.message = undefined;
    this.loading = false;
  }

  request(text: string, caret: number) {
    if (this.session === undefined || this.pending || this.asking) return;
    const query = { session: this.session, text, caret };
    if (this.permitted !== query.session) {
      this.invitation = query;
      return;
    }
    void this.ask(query);
  }

  confirm() {
    const query = this.invitation;
    this.invitation = undefined;
    if (!query || query.session !== this.session) return;
    this.permitted = query.session;
    return query;
  }

  private async ask(query: Query) {
    this.clear();
    this.query = query;
    const { session, text, caret } = query;
    const prefix = remoteCommand(text, caret);
    if (prefix === undefined) {
      this.message = "paperLimit";
      return;
    }
    this.loading = true;
    const timer = setTimeout(() => {
      if (query === this.query) this.message = "paperLoading";
    }, 140);
    try {
      const labels = await this.output().suggest(session, prefix);
      if (query !== this.query || session !== this.session || !labels) return;
      const result = serverOptions(text, caret, labels);
      this.message = result.options.length ? undefined : "paperEmpty";
      if (result.options.length) this.matches = result;
    } catch {
      if (query === this.query) this.message = "paperFailed";
    } finally {
      clearTimeout(timer);
      if (query === this.query) this.loading = false;
    }
  }
}
