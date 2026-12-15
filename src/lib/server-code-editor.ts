import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { classHighlighter } from "@lezer/highlight";

const theme = EditorView.theme({
  "&": { color: "var(--text)", backgroundColor: "var(--field)" },
  "&.cm-focused": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
  ".cm-scroller": { font: "13px/1.5 ui-monospace, Consolas, monospace", overflow: "auto" },
  ".cm-content": { minHeight: "180px", padding: "8px 0", caretColor: "var(--text)" },
  ".cm-gutters": {
    color: "var(--text-muted)",
    backgroundColor: "transparent",
    borderColor: "var(--border)",
  },
  ".tok-keyword, .tok-atom, .tok-bool, .tok-null": { color: "light-dark(#72348a, #d8a5ef)" },
  ".tok-string, .tok-string2": { color: "light-dark(#20623f, #a4dfae)" },
  ".tok-number, .tok-literal": { color: "light-dark(#874500, #ffba78)" },
  ".tok-propertyName, .tok-variableName.tok-definition, .tok-tagName": {
    color: "light-dark(#1d5389, #9acbff)",
  },
  ".tok-typeName, .tok-meta, .tok-heading": { color: "light-dark(#805026, #f1c99d)" },
  ".tok-comment": { color: "var(--text-muted)", fontStyle: "italic" },
});

const commands = StreamLanguage.define({
  token(stream) {
    const start = stream.sol();
    if (stream.eatSpace()) return null;
    if (stream.match(/^#.*/)) return "comment";
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
    if (stream.match(/^@[pares]\b/)) return "variableName";
    if (stream.match(/^[+-]?\d+(?:\.\d+)?\b/)) return "number";
    if (stream.match(/^[\w.:/-]+/)) return start ? "keyword" : null;
    stream.next();
    return null;
  },
});

async function languageFor(path: string): Promise<Extension> {
  const extension = path.split(".").at(-1)?.toLowerCase();
  switch (extension) {
    case "json":
    case "mcmeta":
      return (await import("@codemirror/lang-json")).json();
    case "java":
      return (await import("@codemirror/lang-java")).java();
    case "yml":
    case "yaml":
      return (await import("@codemirror/lang-yaml")).yaml();
    case "js":
    case "ts":
      return (await import("@codemirror/lang-javascript")).javascript({
        typescript: extension === "ts",
      });
    case "html":
      return (await import("@codemirror/lang-html")).html();
    case "xml":
      return (await import("@codemirror/lang-xml")).xml();
    case "css":
      return (await import("@codemirror/lang-css")).css();
    case "md":
      return (await import("@codemirror/lang-markdown")).markdown();
    case "kt":
    case "kts":
      return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).kotlin);
    case "gradle":
      return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/groovy")).groovy);
    case "toml":
      return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/toml")).toml);
    case "mcfunction":
    case "sk":
    case "skript":
      return commands;
    default:
      return StreamLanguage.define(
        (await import("@codemirror/legacy-modes/mode/properties")).properties,
      );
  }
}

export interface EditorOptions {
  value: string;
  readonly: boolean;
  label: string;
}

export async function loadCodeEditor(path: string) {
  const language = await languageFor(path);
  return (
    parent: HTMLElement,
    initial: EditorOptions,
    onedit: (text: string) => void,
    onsave: () => void,
  ) => {
    let options = initial;
    const access = new Compartment();
    function permissions({ readonly, label }: EditorOptions) {
      return [
        EditorState.readOnly.of(readonly),
        EditorView.editable.of(!readonly),
        EditorView.contentAttributes.of({
          "aria-label": label,
          "aria-readonly": String(readonly),
          tabindex: "0",
          spellcheck: "false",
          autocapitalize: "off",
        }),
      ];
    }
    function documentState() {
      return EditorState.create({
        doc: options.value,
        extensions: [
          theme,
          language,
          syntaxHighlighting(classHighlighter),
          lineNumbers(),
          history(),
          access.of(permissions(options)),
          keymap.of([
            {
              key: "Mod-s",
              run: () => {
                onsave();
                return true;
              },
            },
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          EditorView.updateListener.of((update) => {
            if (!update.docChanged) return;
            const value = update.state.doc.toString();
            options = { ...options, value };
            onedit(value);
          }),
        ],
      });
    }
    const view = new EditorView({ state: documentState(), parent });
    return {
      view,
      update(next: EditorOptions) {
        const previous = options;
        options = next;
        if (previous.value !== next.value) {
          // An explicit reload or discard starts a new undo history for the on-disk version.
          view.setState(documentState());
        } else if (previous.readonly !== next.readonly || previous.label !== next.label) {
          view.dispatch({ effects: access.reconfigure(permissions(next)) });
        }
      },
    };
  };
}

export type CodeEditor = ReturnType<Awaited<ReturnType<typeof loadCodeEditor>>>;
