<script lang="ts">
  import { tick } from "svelte";
  import type { CodeEditor } from "#lib/server-code-editor.ts";

  let {
    path,
    value,
    readonly,
    label,
    onedit,
    onsave,
  }: {
    path: string;
    value: string;
    readonly: boolean;
    label: string;
    onedit: (text: string) => void;
    onsave: () => void;
  } = $props();

  // Large files stay in a native editor so even a single minified line never blocks typing.
  const highlight = $derived(value.length <= 128 * 1024 && !path.toLowerCase().endsWith(".txt"));
  let editor = $state.raw<CodeEditor>();
  let plain = $state<HTMLTextAreaElement>();

  function attachEditor(host: HTMLElement) {
    let closed = false;
    let mounted: CodeEditor | undefined;
    void import("#lib/server-code-editor.ts")
      .then(async ({ loadCodeEditor }) => {
        if (closed) return;
        const create = await loadCodeEditor(path);
        if (closed) return;
        const hadFocus = plain && document.activeElement === plain;
        const start = plain?.selectionStart ?? 0;
        const end = plain?.selectionEnd ?? 0;
        const backward = plain?.selectionDirection === "backward";
        mounted = create(host, { value, readonly, label }, onedit, onsave);
        editor = mounted;
        if (hadFocus) {
          mounted.view.dispatch({
            selection: { anchor: backward ? end : start, head: backward ? start : end },
          });
          mounted.view.focus();
        }
      })
      .catch(() => {
        // A missing language chunk leaves the native editor, its selection and its draft intact.
      });
    return () => {
      closed = true;
      if (!mounted) return;
      const focused = mounted.view.hasFocus;
      const { anchor, head } = mounted.view.state.selection.main;
      mounted.view.destroy();
      editor = undefined;
      if (focused) {
        void tick().then(() => {
          if (plain?.isConnected && !plain.hidden) {
            plain.focus({ preventScroll: true });
            plain.setSelectionRange(
              Math.min(anchor, head),
              Math.max(anchor, head),
              anchor > head ? "backward" : "forward",
            );
          }
        });
      }
    };
  }

  $effect(() => {
    editor?.update({ value, readonly, label });
  });

  function shortcut(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      onsave();
    }
  }
</script>

<textarea
  bind:this={plain}
  {value}
  {readonly}
  hidden={!!editor}
  aria-label={label}
  wrap="off"
  spellcheck="false"
  autocapitalize="off"
  autocomplete="off"
  oninput={(event) => onedit(event.currentTarget.value)}
  onkeydown={shortcut}
></textarea>
{#if highlight}
  <div class="code" {@attach attachEditor}></div>
{/if}

<style>
  textarea,
  .code {
    width: 100%;
    min-width: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text);
  }
  textarea {
    min-height: 180px;
    resize: vertical;
    padding: 10px;
    font:
      13px / 1.5 ui-monospace,
      Consolas,
      monospace;
    tab-size: 4;
    background: var(--field);
  }
  .code {
    overflow: hidden;
  }
  .code:empty {
    display: none;
  }
  .code :global(.cm-editor) {
    max-height: min(55vh, 520px);
  }
</style>
