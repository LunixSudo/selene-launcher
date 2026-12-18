import {
  defaultKeymap,
  history,
  historyField,
  historyKeymap,
  indentWithTab,
  redo,
  redoDepth,
  undo,
  undoDepth,
} from "@codemirror/commands";
import { bracketMatching, foldGutter, foldKeymap, syntaxHighlighting } from "@codemirror/language";
import {
  closeSearchPanel,
  gotoLine,
  highlightSelectionMatches,
  openSearchPanel,
  searchKeymap,
  searchPanelOpen,
} from "@codemirror/search";
import { Compartment, countColumn, EditorState, type Extension } from "@codemirror/state";
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { classHighlighter } from "@lezer/highlight";
import { type EditorLanguage, loadEditorLanguage } from "#lib/editor-languages.ts";
import { editorTheme } from "#lib/editor-theme.ts";
import type { EditorLabels } from "#lib/i18n/editor.ts";
import { editorSearch } from "#lib/state/editor-search.svelte.ts";

export interface EditorOptions {
  value: string;
  readonly: boolean;
  label: string;
  words: EditorLabels;
  close: string;
  wrap: boolean;
  language: EditorLanguage;
}

export interface EditorTab {
  language?: EditorLanguage;
  snapshot?: {
    value: string;
    history: unknown;
    anchor: number;
    head: number;
    top: number;
    left: number;
  };
}

interface Actions {
  edit: (text: string) => void;
  save: () => void;
  wrap: () => void;
  update: (status: EditorStatus) => void;
  syntaxError: (failed: boolean) => void;
}

export function editorStatus(state: EditorState) {
  const { head } = state.selection.main;
  const line = state.doc.lineAt(head);
  const offset = head - line.from;
  return {
    line: line.number,
    column: 1 + (offset > 4096 ? offset : countColumn(line.text, state.tabSize, offset)),
    canUndo: undoDepth(state) > 0,
    canRedo: redoDepth(state) > 0,
    searching: searchPanelOpen(state),
  };
}
export type EditorStatus = ReturnType<typeof editorStatus>;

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

// Changing phrases rebuilds the view. Keep the search panel and its inputs
// mounted while a save or a window handoff temporarily makes the file read-only.
function phrases({ words, close }: EditorOptions) {
  return EditorState.phrases.of({
    "Go to line": words.jump,
    go: words.go,
    close,
    "Fold line": words.fold,
    "Unfold line": words.unfold,
    unfold: words.unfold,
  });
}

// Reuse undo history only for an identical document. The disk or the other
// window may have changed a file while its tab was in the background.
export function documentState(
  value: string,
  extensions: Extension,
  snapshot?: EditorTab["snapshot"],
) {
  const saved = snapshot?.value === value ? snapshot : undefined;
  return EditorState.create({
    doc: value,
    selection: saved && { anchor: saved.anchor, head: saved.head },
    extensions: [
      history(),
      saved ? historyField.init(() => saved.history) : [],
      EditorState.allowMultipleSelections.of(true),
      EditorState.changeFilter.of((tr) => !tr.startState.readOnly),
      extensions,
    ],
  });
}

export function createCodeEditor(
  parent: HTMLElement,
  initial: EditorOptions,
  actions: Actions,
  tab?: EditorTab,
) {
  let options = initial;
  const access = new Compartment();
  const translation = new Compartment();
  const wrapping = new Compartment();
  const syntax = new Compartment();
  let parser: Extension = [];
  let generation = 0;
  const search = editorSearch();
  const bindings = keymap.of([
    {
      key: "Mod-s",
      scope: "editor search-panel",
      run: (view) => {
        if (!view.state.readOnly) actions.save();
        return true;
      },
    },
    { key: "Mod-h", run: search.replace, scope: "editor search-panel" },
    { key: "Mod-g", run: gotoLine, preventDefault: true },
    {
      key: "Alt-z",
      run: () => {
        actions.wrap();
        return true;
      },
    },
    ...searchKeymap,
    ...historyKeymap,
    ...foldKeymap,
    ...defaultKeymap,
    indentWithTab,
  ]);

  function state(snapshot?: EditorTab["snapshot"]) {
    return documentState(
      options.value,
      [
        editorTheme,
        access.of(permissions(options)),
        translation.of(phrases(options)),
        wrapping.of(options.wrap ? EditorView.lineWrapping : []),
        lineNumbers(),
        syntax.of(parser),
        syntaxHighlighting(classHighlighter),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        drawSelection(),
        bracketMatching(),
        highlightSelectionMatches({ minSelectionLength: 2 }),
        search.extension,
        bindings,
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            const value = update.state.doc.toString();
            options = { ...options, value };
            actions.edit(value);
          }
          if (
            update.docChanged ||
            update.selectionSet ||
            searchPanelOpen(update.startState) !== searchPanelOpen(update.state)
          ) {
            actions.update(editorStatus(update.state));
          }
        }),
      ],
      snapshot,
    );
  }

  const saved = tab?.snapshot;
  const view = new EditorView({ state: state(saved), parent });
  if (saved?.value === options.value) {
    view.scrollDOM.scrollTop = saved.top;
    view.scrollDOM.scrollLeft = saved.left;
  }
  actions.update(editorStatus(view.state));

  async function loadSyntax() {
    const current = ++generation;
    actions.syntaxError(false);
    try {
      const language = options.language;
      const extension = await loadEditorLanguage(language);
      if (current !== generation) return;
      parser =
        language === "Text" ? [] : [extension, foldGutter({ openText: "▾", closedText: "▸" })];
      view.dispatch({ effects: syntax.reconfigure(parser) });
    } catch {
      if (current !== generation) return;
      parser = [];
      view.dispatch({ effects: syntax.reconfigure(parser) });
      actions.syntaxError(true);
    }
  }
  void loadSyntax();

  return {
    view,
    loadSyntax,
    update(next: EditorOptions) {
      const previous = options;
      options = next;
      if (previous.value !== next.value) {
        view.setState(state());
        actions.update(editorStatus(view.state));
      } else {
        const effects = [];
        if (previous.readonly !== next.readonly || previous.label !== next.label) {
          effects.push(access.reconfigure(permissions(next)));
        }
        if (previous.words !== next.words || previous.close !== next.close) {
          effects.push(translation.reconfigure(phrases(next)));
        }
        if (previous.wrap !== next.wrap) {
          effects.push(wrapping.reconfigure(next.wrap ? EditorView.lineWrapping : []));
        }
        if (effects.length) view.dispatch({ effects });
      }
      if (previous.language !== next.language) void loadSyntax();
    },
    undo() {
      if (!view.state.readOnly && undo(view)) view.focus();
    },
    redo() {
      if (!view.state.readOnly && redo(view)) view.focus();
    },
    jump() {
      gotoLine(view);
    },
    find(toggle = false) {
      if (toggle && searchPanelOpen(view.state)) {
        closeSearchPanel(view);
        view.focus();
      } else openSearchPanel(view);
    },
    destroy() {
      generation++;
      if (tab) {
        const { anchor, head } = view.state.selection.main;
        tab.snapshot = {
          value: options.value,
          history: view.state.field(historyField),
          anchor,
          head,
          top: view.scrollDOM.scrollTop,
          left: view.scrollDOM.scrollLeft,
        };
      }
      view.destroy();
    },
  };
}

export type CodeEditor = ReturnType<typeof createCodeEditor>;
