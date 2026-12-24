export interface CommandDraft {
  text: string;
  start: number;
  end: number;
  direction?: "forward" | "backward" | "none";
}

export class CommandEdits {
  private readonly past: CommandDraft[] = [];
  private readonly future: CommandDraft[] = [];
  private current?: CommandDraft;
  private group = "";
  private time = 0;

  clear() {
    this.past.length = 0;
    this.future.length = 0;
    this.current = undefined;
    this.group = "";
  }

  record(before: CommandDraft, after: CommandDraft, kind = "", time = 0) {
    if (this.current && this.current.text !== before.text) this.clear();
    if (before.text === after.text) return;

    const merge =
      kind &&
      kind === this.group &&
      (kind === "insertCompositionText" ||
        (time - this.time < 1000 &&
          before.start === before.end &&
          before.start === this.current?.end));
    if (!merge) {
      this.past.push(before);
      if (this.past.length > 50) this.past.shift();
    }
    this.group =
      kind === "insertText" ||
      kind === "insertCompositionText" ||
      kind === "deleteContentBackward" ||
      kind === "deleteContentForward"
        ? kind
        : "";
    this.time = time;
    this.current = after;
    this.future.length = 0;
  }

  restore(current: CommandDraft, redo: boolean) {
    if (current.text !== this.current?.text) {
      this.clear();
      return;
    }
    const source = redo ? this.future : this.past;
    const target = redo ? this.past : this.future;
    const draft = source.pop();
    if (!draft) return;
    target.push(current);
    this.current = draft;
    this.group = "";
    return draft;
  }
}
