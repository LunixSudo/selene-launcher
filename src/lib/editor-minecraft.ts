import { StreamLanguage } from "@codemirror/language";

const hashComments = { commentTokens: { line: "#" } };

// Java properties allow escaped separators in keys and continued value lines.
// Testing the whole value keeps a version such as "1.21.1" in a single token.
export const properties = StreamLanguage.define({
  name: "properties",
  languageData: hashComments,
  startState: () => ({ continued: false, key: true }),
  blankLine(state) {
    state.continued = false;
  },
  token(stream, state) {
    if (stream.sol()) {
      state.key = !state.continued;
      state.continued = false;
    }
    if (stream.eatSpace()) return null;
    if (state.key) {
      state.key = false;
      if (stream.match(/^[#!;].*/)) return "comment";
      if (stream.match(/^\[[^\]]+\]/)) return "heading";
      if (stream.match(/^(?:\\.|[^\s:=\\])+/)) return "propertyName";
    }
    if (stream.eat(/[:=]/)) return "operator";
    if (stream.match(/^(?:true|false)\s*$/i)) return "bool";
    if (stream.match(/^[+-]?\d+(?:\.\d+)?\s*$/)) return "number";
    stream.skipToEnd();
    state.continued = /(?:^|[^\\])(?:\\\\)*\\$/.test(stream.current());
    return "string";
  },
});

function commands(skript: boolean) {
  return StreamLanguage.define({
    name: skript ? "Skript" : "MCFunction",
    languageData: skript
      ? hashComments
      : { ...hashComments, closeBrackets: { brackets: ["[", "{", "("], before: ")]}," } },
    startState: () => ({ first: true }),
    token(stream, state) {
      if (stream.sol()) state.first = true;
      if (stream.eatSpace()) return null;
      const first = state.first;
      state.first = false;
      if ((first || skript) && stream.match(/^#.*/)) return "comment";
      if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
      if (stream.match(/^\$\([^)]+\)/) || (skript && stream.match(/^\{[^}]+\}/)))
        return "variableName";
      if (stream.match(/^@[paresn]\b/)) return "typeName";
      if (stream.match(/^(?:true|false)\b/)) return "bool";
      if (stream.match(/^(?:[~^](?:[+-]?\d+(?:\.\d+)?)?|[+-]?\d+(?:\.\d+)?\b)/)) return "number";
      if (first && stream.match(/^\$?\/?[\w:.-]+/)) return "keyword";
      if (stream.match(/^[\w.-]+:[\w./-]+/)) return "propertyName";
      if (stream.match(/^(?:as|at|if|unless|store|in|positioned|else|loop|to|is|of)\b/))
        return "keyword";
      if (!skript && stream.match(/^run\b/)) {
        state.first = true;
        return "keyword";
      }
      if (stream.match(/^[\w./-]+/)) return null;
      stream.next();
      return null;
    },
  });
}

export const mcFunction = commands(false);
export const skript = commands(true);
