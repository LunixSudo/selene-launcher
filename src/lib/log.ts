import type { LogSnapshot } from "#lib/api.ts";

export function retainedLines<T>(current: T[], cursor: number, next: LogSnapshot): T[] {
  if (next.end - next.lines.length !== cursor) return [];
  const dropped = next.first - (cursor - current.length);
  return dropped > 0 ? current.slice(dropped) : current;
}
