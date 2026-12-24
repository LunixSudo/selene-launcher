import type { SuggestionAction, SuggestionBuild } from "./local-servers.ts";
import type { CommandHelp } from "./minecraft/commands.ts";
import { invalidCommandCharacters } from "./server-console.ts";

const encoder = new TextEncoder();
const limit = 4096;

const preference = (id: string) => `selene:paper-completions:${id}`;
const pendingKey = (id: string) => `selene:paper-pending:${id}`;

// A failed write must never make an earlier opt-in take effect on navigation.
const revoked = new Set<string>();

function saveChoice(key: string, value?: string) {
  try {
    if (value === undefined) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
    revoked.delete(key);
    return true;
  } catch {
    revoked.add(key);
    return false;
  }
}

function choice(key: string) {
  if (revoked.has(key)) {
    // When storage is available again, discard the stale value before looking at it.
    saveChoice(key);
    return;
  }
  try {
    return globalThis.window?.localStorage.getItem(key);
  } catch {
    return;
  }
}

// Keep permission on this device. A server archive must never grant it.
export function automaticPaper(id?: string) {
  return !!id && choice(preference(id)) === "1";
}

export function rememberAutomaticPaper(id: string, enabled: boolean) {
  return saveChoice(preference(id), enabled ? "1" : undefined);
}

export function pendingPaper(id: string, target: SuggestionBuild) {
  const saved = choice(pendingKey(id));
  for (const action of ["install", "enable"] as const) {
    if (saved === JSON.stringify([...target, action])) return action;
  }
  return undefined;
}

export function savePendingPaper(id: string, target?: SuggestionBuild, action?: SuggestionAction) {
  return saveChoice(
    pendingKey(id),
    target && action ? JSON.stringify([...target, action]) : undefined,
  );
}

export function remoteCommand(text: string, caret: number) {
  if (!Number.isInteger(caret) || caret < 0 || caret > text.length) return;
  const draft = text.slice(0, caret);
  if (invalidCommandCharacters(draft)) return;
  const prefix = draft.trimStart().replace(/^\//, "").trimStart();
  if (prefix.length * 3 > limit && encoder.encode(prefix).length > limit) return;
  return prefix;
}

export function serverOptions(text: string, caret: number, labels: string[]): CommandHelp {
  const query = remoteCommand(text, caret) ?? "";
  const prefix = query.slice(query.lastIndexOf(" ") + 1);
  let to = caret;
  while (to < text.length && !/\s/.test(text.charAt(to))) to++;
  const unique = new Set<string>();
  for (const label of labels) {
    if (!label.trim() || invalidCommandCharacters(label)) continue;
    unique.add(label);
  }
  return {
    from: caret - prefix.length,
    to,
    prefix,
    options: Array.from(unique, (label) => ({ label })),
  };
}
