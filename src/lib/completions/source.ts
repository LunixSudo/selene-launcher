import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";

export interface Choice extends Completion {
  follow?: boolean;
  swatch?: string;
}

export type Source = (context: CompletionContext) => CompletionResult | null;

export function currentLine({ state, pos }: CompletionContext) {
  const line = state.doc.lineAt(pos);
  return { line, before: state.sliceDoc(line.from, pos), after: state.sliceDoc(pos, line.to) };
}

export function select(
  from: number,
  to: number,
  prefix: string,
  items: readonly Choice[],
): CompletionResult | null {
  const lower = prefix.toLowerCase();
  const options = items.filter((item) => {
    const label = item.label.toLowerCase();
    return (
      label.startsWith(lower) ||
      (label.startsWith("minecraft:") && label.startsWith(lower, "minecraft:".length))
    );
  });
  if (!options.length) return null;
  if (
    options.length === 1 &&
    options[0]?.label === prefix &&
    (!options[0].apply || options[0].apply === prefix)
  )
    return null;
  return { from, to, options, filter: false };
}

export function values(context: CompletionContext, choices: readonly string[]) {
  const { before, after } = currentLine(context);
  const prefix = /[\w.:-]*$/.exec(before)?.[0] ?? "";
  const suffix = /^[\w.:-]*/.exec(after)?.[0] ?? "";
  return select(
    context.pos - prefix.length,
    context.pos + suffix.length,
    prefix,
    choices.map((label) => ({ label, type: "enum", apply: label })),
  );
}
