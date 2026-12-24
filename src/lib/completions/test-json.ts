import { CompletionContext } from "@codemirror/autocomplete";
import { json } from "@codemirror/lang-json";
import { EditorState } from "@codemirror/state";
import type { Provider } from "./index.ts";
import { parseCursor } from "./test-cursor.ts";

export function complete(provider: Provider, text: string, explicit = false) {
  const { doc, pos } = parseCursor(text);
  const state = EditorState.create({ doc, selection: { anchor: pos }, extensions: json() });
  const result = provider.complete(new CompletionContext(state, pos, explicit));
  const apply = result?.options[0]?.apply;
  return {
    labels: result?.options.map(({ label }) => label) ?? [],
    text:
      result && typeof apply === "string"
        ? doc.slice(0, result.from) + apply + doc.slice(result.to ?? pos)
        : doc,
  };
}
