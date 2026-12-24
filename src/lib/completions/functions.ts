import {
  type CompletionContext,
  insertBracket,
  insertCompletionText,
  pickedCompletion,
} from "@codemirror/autocomplete";
import type { EditorState, TransactionSpec } from "@codemirror/state";
import type { CommandResources } from "#lib/local-servers.ts";
import type { CommandGuide } from "#lib/minecraft/commands.ts";
import { functionLine, macroHelp } from "./function-line.ts";
import type { Choice } from "./source.ts";

export function compoundEdit(
  state: EditorState,
  name: string,
  from: number,
  to: number,
): TransactionSpec {
  const insert = insertCompletionText(state, name, from, to);
  const word = state.update(insert);
  const pair = insertBracket(word.state, "{");
  if (!pair) return insertCompletionText(state, `${name}{`, from, to);

  // Compose once so that the closing-bracket marker uses the final document positions.
  return {
    ...insert,
    changes: word.changes.compose(pair.changes),
    selection: pair.selection,
    effects: pair.effects,
  };
}

function insertCompound(name: string): Choice["apply"] {
  return (view, item, from, to) =>
    view.dispatch({
      ...compoundEdit(view.state, name, from, to),
      annotations: pickedCompletion.of(item),
    });
}

function assistance(guide: CommandGuide, state: EditorState, pos: number, explicit: boolean) {
  const line = state.doc.lineAt(pos);
  const command = functionLine(state.doc, line, guide.functionMacros);
  if (!command || pos < command.from) return;
  const { joined, text } = command;
  const cursor = pos - command.from + joined;
  if (!explicit && !text.slice(0, cursor).trim()) return;
  const help = macroHelp(state.doc, pos, text, cursor) ?? guide.complete(text, cursor);
  if (!help) return;
  const offset = command.from - joined;
  const to = offset + help.to;
  return {
    help,
    from: Math.max(command.from, offset + help.from),
    to,
    fixed: text.slice(help.from, joined),
    atEnd: line.to === to,
  };
}

export function functions(base: CommandGuide, resources?: Promise<CommandResources | undefined>) {
  let guide = base;
  void resources?.then((world) => {
    if (world) guide = base.withResources(world);
  });
  return {
    complete({ state, pos, explicit }: CompletionContext) {
      const match = assistance(guide, state, pos, explicit);
      if (!match?.help.options.length) return null;
      const { help, from, to, atEnd, fixed } = match;
      const options: Choice[] = [];
      for (const { label, separator, detail, follow, swatch } of help.options) {
        if (fixed && !label.startsWith(fixed)) continue;
        const text = label.slice(fixed.length) + (atEnd && separator ? separator : "");
        options.push({
          label,
          detail,
          swatch,
          type: "keyword",
          apply: atEnd && text.endsWith("{") ? insertCompound(text.slice(0, -1)) : text,
          follow: follow && (atEnd || !separator),
        });
      }
      if (!options.length) return null;
      if (
        options.length === 1 &&
        options[0]?.apply === help.prefix.slice(fixed.length) &&
        pos === to &&
        !explicit
      )
        return null;
      return { from, to, options, filter: false as const };
    },
    hint(state: EditorState) {
      const { head } = state.selection.main;
      if (!head || !" \t=:,{[".includes(state.sliceDoc(head - 1, head))) return;
      if (state.doc.lineAt(head).to !== head && !"]}".includes(state.sliceDoc(head, head + 1)))
        return;
      const match = assistance(guide, state, head, false);
      if (!match || match.help.options.length || match.help.prefix) return;
      return match.help.usage;
    },
  };
}
