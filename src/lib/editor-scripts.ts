import { StreamLanguage } from "@codemirror/language";

const hashComments = { commentTokens: { line: "#" } };

export const batch = StreamLanguage.define({
  name: "Batch",
  languageData: { commentTokens: { line: "rem" } },
  token(stream) {
    if (stream.sol()) {
      if (stream.match(/^\s*@?(?:rem\b|::).*/i)) return "comment";
      if (stream.match(/^\s*:\w\S*/)) return "labelName";
    }
    if (stream.eatSpace()) return null;
    if (stream.match(/^(?:%[^%\s]+%|![^!\s]+!|%[0-9*]|%%\w)/)) return "typeName";
    if (stream.match(/^"(?:[^"]|"")*"?/)) return "string";
    if (
      stream.match(
        /^(?:call|cd|chdir|cls|copy|del|do|echo|else|endlocal|errorlevel|exist|exit|for|goto|if|in|md|move|not|off|on|pause|pushd|popd|rem|set|setlocal|shift|start|title|type)\b/i,
      )
    )
      return "keyword";
    if (stream.match(/^\d+\b/)) return "number";
    if (stream.match(/^[&|><=@]+/)) return "operator";
    if (!stream.match(/^[\w.-]+/)) stream.next();
    return null;
  },
});

export const makefile = StreamLanguage.define({
  name: "Makefile",
  languageData: hashComments,
  token(stream) {
    if (stream.sol()) {
      if (stream.match(/^[^\s:#=]+(?=\s*:(?!=))/)) return "labelName";
      if (stream.match(/^[\w.-]+(?=\s*[:+?!]?=)/)) return "propertyName";
    }
    if (stream.eatSpace()) return null;
    if (stream.match(/^#.*/)) return "comment";
    if (stream.match(/^\$(?:\([^)]+\)|\{[^}]+\}|.)/)) return "typeName";
    if (
      stream.match(
        /^(?:-?include|ifdef|ifndef|ifeq|ifneq|else|endif|define|endef|export|override)\b/,
      )
    )
      return "keyword";
    if (stream.match(/^(?:[:+?!]?=|:)/)) return "operator";
    if (!stream.match(/^[\w.-]+/)) stream.next();
    return null;
  },
});

function gitPatterns(attributes: boolean) {
  return StreamLanguage.define({
    name: attributes ? "Gitattributes" : "Gitignore",
    languageData: hashComments,
    startState: () => ({ pattern: true }),
    token(stream, state) {
      if (stream.sol()) {
        state.pattern = true;
        if (stream.match(/^#.*/)) return "comment";
        if (stream.eat("!")) return "keyword";
      }
      if (stream.eatSpace()) {
        if (attributes) state.pattern = false;
        return null;
      }
      if (stream.match(/^[*?]+/)) return "operator";
      if (stream.match(/^[^\s*?]+/)) return state.pattern ? "string" : "propertyName";
      stream.next();
      return null;
    },
  });
}

export const gitignore = gitPatterns(false);
export const gitattributes = gitPatterns(true);
