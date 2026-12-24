import { completionStatus, startCompletion } from "@codemirror/autocomplete";
import { historyField, undo, undoDepth } from "@codemirror/commands";
import { ensureSyntaxTree, language } from "@codemirror/language";
import { SearchQuery, search } from "@codemirror/search";
import { Compartment, EditorState, Text, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { classHighlighter, highlightTree } from "@lezer/highlight";
import { expect, test } from "vitest";
import { suggestions } from "./completions/bindings.ts";
import { editorContents, editorDocument } from "./editor-document.ts";
import { editorLanguage, languageNames, loadEditorLanguage } from "./editor-languages.ts";
import { documentState, editorStatus } from "./server-code-editor.ts";
import { EditorSearch, searchMatches } from "./state/editor-search.svelte.ts";

test("the editor uses LF and preserves the UTF-8 signature and prevailing on-disk separator", () => {
  const bytes = "\uFEFFalpha\nbeta\r\ngamma\r\n";
  const { text, eol } = editorDocument(bytes);
  expect(text).toBe("alpha\nbeta\ngamma\n");
  expect(eol).toBe("CRLF");
  expect(editorContents(text, bytes)).toBe(bytes);
  expect(editorContents(`${text}delta`, bytes)).toBe("\uFEFFalpha\r\nbeta\r\ngamma\r\ndelta");
  expect(editorContents("a\nb", "1\r2")).toBe("a\rb");
  expect(editorContents("a\nb", null)).toBe("a\nb");
  expect(editorContents("a\nb", "1\n2\r\n")).toBe("a\nb");
  expect(editorContents("a\nb", "1\r\n2\n")).toBe("a\r\nb");
});

test("syntax is detected by filename and extension in server and system paths", () => {
  for (const [path, name] of [
    ["C:\\test.ts\\src\\App.TSX", "TSX"],
    ["staging/config.YmL", "YAML"],
    ["pack.mcmeta", "JSON"],
    ["main.mcfunction", "MCFunction"],
    ["a.sk", "Skript"],
    ["server.properties", "Properties"],
    ["settings.gradle.kts", "Kotlin"],
    ["src/CMakeLists.txt", "CMake"],
    ["Dockerfile.dev", "Dockerfile"],
    ["Makefile", "Makefile"],
    ["src/.gitignore", "Gitignore"],
    ["build.cmd", "Batch"],
    ["app.ps1", "PowerShell"],
    ["index.php", "PHP"],
    ["readme.unknown", "Text"],
    ["v1.2/README", "Text"],
    ["plain.txt", "Text"],
    ["__proto__", "Text"],
  ] as const)
    expect(editorLanguage(path), path).toBe(name);
});

test.each(languageNames)(
  "the %s mode can create a parser on demand",
  async (name) => {
    const state = EditorState.create({
      doc: 'key = "value"\n# test\n{ "v": 2 }',
      extensions: await loadEditorLanguage(name),
    });
    if (name === "Text") expect(state.facet(language)).toBeNull();
    else {
      expect(state.facet(language)).not.toBeNull();
      expect(ensureSyntaxTree(state, state.doc.length, 1000)?.length).toBe(state.doc.length);
    }
  },
  20000,
);

test("Minecraft settings distinguish keys, booleans, numbers, comments and continued values", async () => {
  const doc = "# Server\nonline-mode=true\nserver-port=25565\nmotd=one\\\n  two";
  const state = EditorState.create({ doc, extensions: await loadEditorLanguage("Properties") });
  const tree = ensureSyntaxTree(state, doc.length);
  if (!tree) throw new Error("Missing properties parser");
  const spans: string[] = [];
  highlightTree(tree, classHighlighter, (from, to, style) => {
    spans.push(`${style} ${doc.slice(from, to)}`);
  });
  expect(spans).toContain("tok-comment # Server");
  expect(spans).toContain("tok-propertyName online-mode");
  expect(spans).toContain("tok-bool true");
  expect(spans).toContain("tok-number 25565");
  expect(spans).toContain("tok-string two");
});

test("returning to a tab restores undo and selection unless its disk version changed", () => {
  let state = documentState("a", search());
  state = state.update({ changes: { from: 1, insert: "\n\tx" }, selection: { anchor: 4 } }).state;
  const snapshot = {
    value: state.doc.toString(),
    selection: state.selection,
    history: state.field(historyField),
    top: 0,
    left: 0,
  };
  state = documentState(snapshot.value, search(), snapshot);
  expect(editorStatus(state)).toMatchObject({ line: 2, column: 6, canUndo: true });
  undo({ state, dispatch: (tr) => (state = tr.state) });
  expect(state.doc.toString()).toBe("a");
  const updated = documentState("new", search(), snapshot);
  expect(undoDepth(updated)).toBe(0);
  expect(updated.selection.main.head).toBe(0);
});

test("read-only documents reject edits and still support selection and search", () => {
  const initial = documentState("alpha\nbeta", [EditorState.readOnly.of(true), search()]);
  const edited = initial.update({ changes: { from: 0, insert: "X" } }).state;
  expect(edited.doc.toString()).toBe("alpha\nbeta");
  const selected = edited.update({ selection: { anchor: 6, head: 10 } }).state;
  expect(selected.sliceDoc(selected.selection.main.from, selected.selection.main.to)).toBe("beta");
  expect(searchMatches(new SearchQuery({ search: "BETA" }), selected.doc)).toHaveLength(1);
});

test("search distinguishes case, words and invalid expressions and caps large counts", () => {
  const doc = Text.of(["a A ab", "a"]);
  expect(searchMatches(new SearchQuery({ search: "a" }), doc)).toHaveLength(4);
  expect(
    searchMatches(new SearchQuery({ search: "a", caseSensitive: true, wholeWord: true }), doc),
  ).toHaveLength(2);
  expect(searchMatches(new SearchQuery({ search: "[", regexp: true }), doc)).toEqual([]);
  expect(
    searchMatches(new SearchQuery({ search: "a" }), Text.of(["a".repeat(20000)])),
  ).toHaveLength(501);
});

test("a read-only handoff cancels pending completions and keeps the editor field mounted", () => {
  const permissions = new Compartment();
  const mode = (readOnly: boolean) => [EditorState.readOnly.of(readOnly), suggestions(readOnly)];
  const view = {
    state: EditorState.create({
      extensions: [
        permissions.of(mode(false)),
        EditorState.languageData.of(() => [{ autocomplete: ["difficulty"] }]),
      ],
    }),
    dispatch(spec: TransactionSpec) {
      this.state = this.state.update(spec).state;
    },
  };
  view.dispatch({
    changes: { from: 0, insert: "diff" },
    selection: { anchor: 4 },
    userEvent: "input.type",
  });
  expect(completionStatus(view.state)).toBe("pending");
  view.dispatch({ effects: permissions.reconfigure(mode(true)) });
  expect(completionStatus(view.state)).toBeNull();
  expect(startCompletion(view as EditorView)).toBe(true);
  expect(completionStatus(view.state)).toBeNull();
  view.dispatch({ effects: permissions.reconfigure(mode(false)) });
  expect(startCompletion(view as EditorView)).toBe(true);
  expect(completionStatus(view.state)).toBe("pending");
});

test("replace all follows live read-only changes and is a single undo step", () => {
  const permissions = new Compartment();
  const view = {
    state: documentState("one ONE none", [search(), permissions.of(EditorState.readOnly.of(true))]),
    dispatch(spec: TransactionSpec) {
      this.state = this.state.update(spec).state;
      controls.state = this.state;
    },
  };
  const controls = new EditorSearch(view as EditorView);
  controls.update({ search: "one", replace: "two", wholeWord: true });
  expect(controls.count).toBe("2");
  controls.replace(true);
  expect(view.state.doc.toString()).toBe("one ONE none");
  view.dispatch({ effects: permissions.reconfigure(EditorState.readOnly.of(false)) });
  controls.replace(true);
  expect(view.state.doc.toString()).toBe("two two none");
  expect(controls.count).toBe("0");
  expect(undoDepth(view.state)).toBe(1);
});
