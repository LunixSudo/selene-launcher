export type LineEnding = "LF" | "CRLF" | "CR";

const separators: Record<LineEnding, string> = { LF: "\n", CRLF: "\r\n", CR: "\r" };

function lineEnding(source: string): LineEnding {
  if (!source.includes("\r")) return "LF";
  const counts = { CRLF: 0, CR: 0, LF: 0 };
  let first: LineEnding | undefined;
  for (let i = 0; i < source.length; i++) {
    let kind: LineEnding;
    if (source[i] === "\n") kind = "LF";
    else if (source[i] === "\r") {
      kind = source[i + 1] === "\n" ? "CRLF" : "CR";
      if (kind === "CRLF") i++;
    } else continue;
    first ??= kind;
    counts[kind]++;
  }
  let common = first ?? "LF";
  for (const kind of ["CRLF", "LF", "CR"] as const) {
    if (counts[kind] > counts[common]) common = kind;
  }
  return common;
}

export function editorDocument(original: string) {
  return {
    text: original.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n"),
    eol: lineEnding(original),
  };
}

// Pass the original bytes to the native conflict check, including the UTF-8 signature if present.
// CodeMirror only gets LF line endings and no signature.
export function editorContents(text: string, original: string | null): string {
  if (original === null) return text;
  const before = editorDocument(original);
  if (before.text === text) return original;
  const bom = original.startsWith("\uFEFF") && !text.startsWith("\uFEFF") ? "\uFEFF" : "";
  return bom + (before.eol === "LF" ? text : text.replace(/\n/g, separators[before.eol]));
}
