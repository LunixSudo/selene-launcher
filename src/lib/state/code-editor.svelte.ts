import { tick, untrack } from "svelte";
import type { LineEnding } from "#lib/editor-document.ts";
import { type EditorLanguage, editorLanguage } from "#lib/editor-languages.ts";
import { editorText } from "#lib/i18n/editor.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import type {
  CodeEditor,
  EditorOptions,
  EditorStatus,
  EditorTab,
} from "#lib/server-code-editor.ts";
import { shortcutCode } from "#lib/shortcut-code.ts";

export interface CodeEditorProps {
  serverId?: string;
  version?: string;
  path: string;
  value: string;
  readonly: boolean;
  label: string;
  expanded?: boolean;
  eol?: LineEnding;
  tab?: EditorTab;
  onedit: (text: string) => void;
  onsave: () => void;
}

let wrapping = $state(false);
let zoom = $state(0);

export class CodeEditorController {
  editor = $state.raw<CodeEditor>();
  status = $state.raw<EditorStatus>();
  language = $state<EditorLanguage>("Text");
  plain = $state<HTMLTextAreaElement>();
  failed = $state(false);
  syntaxFailed = $state(false);
  private retryCount = $state(0);
  palette = $state(false);
  size = $derived.by(() => (this.props().expanded ? 14 : 13) + zoom);

  get commands() {
    const labels = editorText();
    return [
      ...(this.editor?.commands() ?? []),
      { value: "larger", label: labels.zoomIn, shortcut: "Ctrl++" },
      { value: "smaller", label: labels.zoomOut, shortcut: "Ctrl+−" },
      { value: "normal", label: labels.resetZoom, shortcut: "Ctrl+0" },
    ];
  }

  private zoomBy(delta: number) {
    zoom = delta ? Math.max(-3, Math.min(12, zoom + delta)) : 0;
    void tick().then(() => this.editor?.view.requestMeasure());
  }

  dismiss = () => {
    this.palette = false;
  };

  run = async (value: string) => {
    this.dismiss();
    await tick();
    const editor = this.editor;
    if (!editor) return;
    editor.view.focus();
    if (value === "larger" || value === "smaller" || value === "normal") {
      this.zoomBy(value === "larger" ? 1 : value === "smaller" ? -1 : 0);
    } else {
      editor
        .commands()
        .find((item) => item.value === value)
        ?.run(editor.view);
    }
  };

  constructor(private readonly props: () => CodeEditorProps) {
    this.language = untrack(() => {
      const { path, value, tab } = props();
      // Long minified files start without a parser. Search, undo and an
      // explicit language choice remain available in the virtualized view.
      return tab?.language ?? (value.length > 128 * 1024 ? "Text" : editorLanguage(path));
    });
    $effect(() => {
      const editor = this.editor;
      if (!editor) return;
      const options = this.options();
      untrack(() => editor.update(options));
    });
  }

  get wrapping() {
    return wrapping;
  }

  private options(): EditorOptions {
    const { path, serverId, version, value, readonly, label } = this.props();
    return {
      path,
      serverId,
      version,
      value,
      readonly,
      label,
      words: editorText(),
      close: t("window.close"),
      wrap: wrapping,
      language: this.language,
    };
  }

  setLanguage(value: EditorLanguage) {
    this.language = value;
    const { tab } = this.props();
    if (tab) tab.language = value;
    this.editor?.view.focus();
  }

  toggleWrap() {
    wrapping = !wrapping;
    this.editor?.view.focus();
  }

  retry() {
    if (this.editor) void this.editor.loadSyntax();
    else {
      this.failed = false;
      this.retryCount++;
    }
  }

  attach = (host: HTMLElement) => {
    void this.retryCount;
    let closed = false;
    let mounted: CodeEditor | undefined;
    void import("#lib/server-code-editor.ts")
      .then(({ createCodeEditor }) => {
        if (closed) return;
        const plain = this.plain;
        const focused = plain && document.activeElement === plain;
        mounted = createCodeEditor(
          host,
          this.options(),
          {
            edit: (text) => this.props().onedit(text),
            save: () => this.props().onsave(),
            wrap: () => this.toggleWrap(),
            update: (status) => (this.status = status),
            syntaxError: (failed) => (this.syntaxFailed = failed),
          },
          this.props().tab,
        );
        this.editor = mounted;
        if (focused) {
          const { selectionStart: start, selectionEnd: end, selectionDirection } = plain;
          const backward = selectionDirection === "backward";
          mounted.view.dispatch({
            selection: { anchor: backward ? end : start, head: backward ? start : end },
            scrollIntoView: true,
          });
          mounted.view.focus();
        } else if (this.props().expanded && document.activeElement === document.body) {
          mounted.view.focus();
        }
      })
      .catch(() => {
        if (closed) return;
        mounted?.destroy();
        mounted = undefined;
        this.editor = undefined;
        host.replaceChildren();
        this.failed = true;
      });
    return () => {
      closed = true;
      mounted?.destroy();
    };
  };

  shortcut = (event: KeyboardEvent) => {
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.altKey ||
      (!event.ctrlKey && !event.metaKey) ||
      document.querySelector("dialog[open]")
    )
      return;
    const target = event.target;
    const code = shortcutCode(event);
    const inside = target instanceof Element && target.closest(".cm-editor");
    if (this.editor && (inside || this.props().expanded)) {
      if (event.shiftKey && code === "KeyP") {
        event.preventDefault();
        this.palette = true;
        return;
      }
      if (["Equal", "Minus", "Digit0", "NumpadAdd", "NumpadSubtract", "Numpad0"].includes(code)) {
        event.preventDefault();
        this.zoomBy(code.endsWith("0") ? 0 : code === "Equal" || code === "NumpadAdd" ? 1 : -1);
        return;
      }
    }
    if (event.shiftKey) return;
    const { expanded, readonly, onsave } = this.props();
    if (
      event.target !== this.plain &&
      (!expanded ||
        (event.target instanceof Element &&
          event.target.closest(".cm-editor, input, textarea, select, [contenteditable]")))
    )
      return;
    if (code === "KeyS") {
      event.preventDefault();
      if (!readonly) onsave();
    } else if (this.editor && code === "KeyF") {
      event.preventDefault();
      this.editor.find();
    } else if (this.editor && code === "KeyG") {
      event.preventDefault();
      this.editor.jump();
    }
  };
}
