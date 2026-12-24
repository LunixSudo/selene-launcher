export function parseCursor(source: string) {
  const pos = source.indexOf("|");
  if (pos < 0 || pos !== source.lastIndexOf("|")) {
    throw new Error("Expected exactly one cursor marker");
  }
  return { doc: source.slice(0, pos) + source.slice(pos + 1), pos };
}
