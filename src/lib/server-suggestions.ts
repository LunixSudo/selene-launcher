import type { CommandHelp } from "./minecraft/commands.ts";

const encoder = new TextEncoder();
const limit = 4096;

export function remoteCommand(text: string, caret: number) {
  const prefix = text.slice(0, caret).trimStart().replace(/^\//, "").trimStart();
  if (/\p{Cc}/u.test(prefix) || encoder.encode(prefix).length > limit) return;
  return prefix;
}

export function serverOptions(text: string, caret: number, labels: string[]): CommandHelp {
  const query = remoteCommand(text, caret) ?? "";
  const prefix = query.slice(query.lastIndexOf(" ") + 1);
  let to = caret;
  while (to < text.length && !/\s/.test(text.charAt(to))) to++;
  const unique = new Set<string>();
  for (const label of labels) {
    if (!label.trim() || /[\p{Cc}\u2028\u2029]/u.test(label)) continue;
    unique.add(label);
  }
  return {
    from: caret - prefix.length,
    to,
    prefix,
    options: Array.from(unique, (label) => ({ label })),
  };
}
