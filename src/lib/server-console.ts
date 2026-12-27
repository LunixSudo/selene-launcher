import type { Candidate, CommandHelp } from "./minecraft/commands.ts";

export const MAX_COMMAND_BYTES = 32 * 1024;
const encoder = new TextEncoder();

export function commandMenu(logHeight: number) {
  // Two 12px gaps around the log minus the 6px gap above the input.
  const maxHeight = logHeight + 18;
  const frame = 10;
  const compact = maxHeight < 3 * 29 + 32 + frame;
  const rowHeight = compact ? 24 : 29;
  const footerHeight = compact ? 26 : 32;
  const capacity = Math.floor((maxHeight - footerHeight - frame) / rowHeight);
  const rows = Math.max(1, Math.min(5, capacity));
  return { rows, rowHeight, footerHeight, maxHeight };
}

export function commandText(input: string) {
  return input.trim().replace(/^\//, "").trimStart();
}

export function invalidCommandCharacters(input: string) {
  // Check the original text before trimming. Never join lines or replace an incomplete UTF-16 pair.
  return /[\p{Cc}\p{Cs}\u2028\u2029]/u.test(input);
}

export function invalidCommand(input: string) {
  const text = commandText(input);
  return (
    invalidCommandCharacters(input) ||
    (text.length * 3 > MAX_COMMAND_BYTES && encoder.encode(text).length > MAX_COMMAND_BYTES)
  );
}

export function completeCommand(value: string, help: CommandHelp, candidate: Candidate) {
  const { from, to } = help;
  const suffix = value.slice(to);
  const separator = candidate.separator ?? "";
  const replacement = candidate.label + (suffix ? "" : separator);
  const text = value.slice(0, from) + replacement + suffix;
  const caret = from + replacement.length + (suffix.startsWith(separator) ? separator.length : 0);
  return { text, caret };
}

export class CommandHistory {
  readonly #sent: string[] = [];
  #index = 0;
  #draft = "";

  remember(input: string) {
    if (this.#sent.at(-1) !== input) this.#sent.push(input);
    if (this.#sent.length > 50) this.#sent.shift();
    this.reset();
  }

  reset() {
    this.#index = this.#sent.length;
    this.#draft = "";
  }

  move(delta: 1 | -1, input: string) {
    if (this.#index === this.#sent.length) this.#draft = input;
    this.#index = Math.max(0, Math.min(this.#sent.length, this.#index + delta));
    return this.#sent[this.#index] ?? this.#draft;
  }
}
