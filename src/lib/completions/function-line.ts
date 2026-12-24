import type { Line, Text } from "@codemirror/state";
import type { CommandHelp } from "#lib/minecraft/commands.ts";

const MAX_LENGTH = 16_384;
const MAX_LINES = 128;

export function functionLine(doc: Text, line: Line, macros: boolean) {
  if (line.length > MAX_LENGTH) return;
  if (!macros && line.text.trimStart().startsWith("$")) return;
  const segments: string[] = [];
  let length = 0;
  if (macros) {
    for (let n = line.number - 1; n > 0; n--) {
      const previous = doc.line(n);
      if (previous.length > MAX_LENGTH) break;
      const trimmed = previous.text.trim();
      if (!trimmed.endsWith("\\") || trimmed.startsWith("#")) break;
      length += trimmed.length - 1;
      if (length + line.length > MAX_LENGTH || segments.length >= MAX_LINES) return;
      segments.push(trimmed.slice(0, -1));
    }
  }
  if (!segments.length) return { text: line.text, from: line.from, joined: 0 };
  const tail = line.text.trimStart();
  const from = line.to - tail.length;
  return { text: segments.reverse().join("") + tail, from, joined: length };
}

function parameters(doc: Text, pos: number) {
  const result = new Set<string>();
  const number = doc.lineAt(pos).number;
  const first = doc.length <= 65_536 ? 1 : Math.max(1, number - 512);
  const end = doc.length <= 65_536 ? doc.lines + 1 : Math.min(doc.lines + 1, number + 513);
  let offset = doc.line(first).from;
  let continued = false;
  for (const text of doc.iterLines(first, end)) {
    const macro: boolean = continued || /^\s*\$/.test(text);
    if (macro) {
      for (const found of text.matchAll(/\$\(\w+\)/g)) {
        const start = offset + found.index;
        if (pos < start || pos > start + found[0].length) result.add(found[0]);
      }
    }
    continued = macro && text.trimEnd().endsWith("\\");
    offset += text.length + 1;
  }
  return [...result].sort();
}

export function macroHelp(
  doc: Text,
  pos: number,
  text: string,
  cursor: number,
): CommandHelp | undefined {
  if (!text.trimStart().startsWith("$")) return;
  const partial = /\$\(\w*$/.exec(text.slice(0, cursor))?.[0];
  if (!partial) return;
  const rest = /^\w*\)?/.exec(text.slice(cursor))?.[0] ?? "";
  const options = parameters(doc, pos)
    .filter((label) => label.startsWith(partial))
    .map((label) => ({ label }));
  return { from: cursor - partial.length, to: cursor + rest.length, prefix: partial, options };
}
