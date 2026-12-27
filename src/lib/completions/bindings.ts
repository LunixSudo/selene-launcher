import {
  acceptCompletion,
  autocompletion,
  CompletionContext,
  type CompletionResult,
  completeAnyWord,
  completionStatus,
  insertCompletionText,
  pickedCompletion,
} from "@codemirror/autocomplete";
import { EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, keymap, WidgetType } from "@codemirror/view";
import type { Provider } from "./index.ts";
import type { Choice } from "./source.ts";

const writable = autocompletion({
  activateOnTypingDelay: 35,
  interactionDelay: 0,
  maxRenderedOptions: 18,
  icons: false,
  addToOptions: [
    {
      position: 20,
      render(item: Choice, _state, view) {
        if (!item.swatch) return null;
        const sample = view.dom.ownerDocument.createElement("span");
        sample.className = "command-swatch";
        sample.style.backgroundColor = item.swatch;
        sample.setAttribute("aria-hidden", "true");
        return sample;
      },
    },
  ],
  activateOnCompletion: (item: Choice) => !!item.follow,
});

// Pending queries can still read the completion field after the window loses write access.
const readOnlyMode = autocompletion({ override: [], defaultKeymap: false });

export function suggestions(readOnly: boolean) {
  return readOnly ? readOnlyMode : writable;
}

class ArgumentHint extends WidgetType {
  constructor(readonly label: string) {
    super();
  }

  override eq(other: ArgumentHint) {
    return this.label === other.label;
  }

  override toDOM(view: EditorView) {
    const hint = view.dom.ownerDocument.createElement("span");
    hint.className = "cm-argument";
    hint.textContent = this.label;
    hint.setAttribute("aria-hidden", "true");
    return hint;
  }
}

function accept(view: EditorView, provider: Provider) {
  const { state } = view;
  if (
    state.readOnly ||
    view.composing ||
    !state.selection.main.empty ||
    state.selection.ranges.length > 1
  )
    return false;
  if (acceptCompletion(view)) return true;

  const hint = provider.hint?.(state);
  if (hint) {
    view.dispatch({ effects: EditorView.announce.of(hint) });
    return true;
  }

  // A fast typist can press Tab before CodeMirror runs its scheduled query.
  if (completionStatus(state) !== "pending") return false;
  const pos = state.selection.main.head;
  const result = provider.complete(new CompletionContext(state, pos, false, view));
  const first = result?.options[0];
  if (!result || !first) return false;
  const { from, to = pos } = result;
  if (typeof first.apply === "function") first.apply(view, first, from, to);
  else
    view.dispatch({
      ...insertCompletionText(state, first.apply ?? first.label, from, to),
      annotations: pickedCompletion.of(first),
    });
  return true;
}

export function completionBindings(provider: Provider): Extension {
  const update: CompletionResult["update"] = (_result, _from, _to, context) => query(context);

  function query(context: CompletionContext): CompletionResult | null {
    const result = provider.complete(context);
    if (result?.filter !== false || context.state.doc.length > 65_536) return result;
    return { ...result, update };
  }

  const source = (context: CompletionContext) => {
    const result = query(context);
    if (!result && provider.words && context.explicit && !context.state.readOnly)
      return completeAnyWord(context);
    return result;
  };
  const hint = provider.hint;
  return [
    EditorState.languageData.of((state) => (state.readOnly ? [] : [{ autocomplete: source }])),
    keymap.of([{ key: "Tab", run: (view) => accept(view, provider) }]),
    hint
      ? EditorView.decorations.compute(["doc", "selection", EditorState.readOnly], (state) => {
          if (state.readOnly || !state.selection.main.empty || state.selection.ranges.length !== 1)
            return Decoration.none;
          const label = hint(state);
          if (!label) return Decoration.none;
          const marker = Decoration.widget({ widget: new ArgumentHint(label), side: 1 });
          return Decoration.set(marker.range(state.selection.main.head));
        })
      : [],
  ];
}
