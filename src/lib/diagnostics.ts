import { isCommandError } from "#lib/api.ts";

export function errorLocation(filename: string, line: number, column: number) {
  const file = filename.split(/[?#]/, 1)[0]?.split(/[\\/]/).at(-1);
  return [file || "interface", line, column].join(":");
}

export function rejectionSummary(reason: unknown): string {
  if (reason instanceof Error) {
    return (reason.stack || reason.message)
      .slice(0, 2000)
      .replace(/(https?:\/\/[^\s?#]+)[?#][^\s)]*/g, "$1");
  }
  if (
    isCommandError(reason) &&
    typeof reason.kind === "string" &&
    /^[a-z][a-zA-Z]{0,48}$/.test(reason.kind)
  ) {
    return reason.kind;
  }
  return typeof reason;
}
