<script lang="ts">
  import { type EditorLanguage, languageNames } from "#lib/editor-languages.ts";
  import { editorText } from "#lib/i18n/editor.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { CodeEditorController, type CodeEditorProps } from "#lib/state/code-editor.svelte.ts";
  import EditorIcon from "./EditorIcon.svelte";
  import EditorPicker from "./EditorPicker.svelte";

  let props: CodeEditorProps = $props();
  const controller = new CodeEditorController(() => props);
  const editor = $derived(controller.editor);
  const status = $derived(controller.status);
  const labels = $derived(editorText());
</script>

<svelte:window onkeydowncapture={controller.shortcut} />

{#if controller.palette}
  <EditorPicker
    label={labels.commands}
    choices={controller.commands}
    select={controller.run}
    dismiss={controller.dismiss}
  />
{/if}
<div
  class={["code-editor", { expanded: props.expanded }]}
  style:--editor-size="{controller.size}px"
>
  {#if controller.failed || controller.syntaxFailed}
    <div class="notice" role="alert">
      {controller.failed ? labels.loadError : labels.syntaxError}
      <button type="button" onclick={() => controller.retry()}>{t("account.retry")}</button>
    </div>
  {/if}
  <div class="surface">
    <textarea
      class="reveal"
      bind:this={controller.plain}
      value={editor ? "" : props.value}
      readonly={props.readonly}
      hidden={!!editor}
      aria-label={props.label}
      wrap={controller.wrapping ? "soft" : "off"}
      spellcheck="false"
      autocapitalize="off"
      autocomplete="off"
      oninput={(event) => props.onedit(event.currentTarget.value)}
    ></textarea>
    <div class="code reveal" {@attach controller.attach}></div>
  </div>
  {#if editor && status}
    <div class="tools reveal">
      <button
        type="button"
        aria-label={labels.commands}
        aria-keyshortcuts="Control+Shift+P"
        title={`${labels.commands} (Ctrl+Shift+P)`}
        onclick={() => (controller.palette = true)}
      >
        <EditorIcon name="commands" />
        <span class="command-label">{labels.commands}</span>
      </button>
      <span class="divider"></span>
      <button
        type="button"
        disabled={props.readonly || !status.canUndo}
        title={`${labels.undo} (Ctrl+Z)`}
        aria-label={labels.undo}
        onclick={() => editor?.undo()}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="M7 3 2.5 7.5 7 12M3 7.5h9a4.5 4.5 0 1 1 0 9H8" />
        </svg>
      </button>
      <button
        type="button"
        disabled={props.readonly || !status.canRedo}
        title={`${labels.redo} (Ctrl+Y)`}
        aria-label={labels.redo}
        onclick={() => editor?.redo()}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="m13 3 4.5 4.5L13 12m4-4.5H8a4.5 4.5 0 1 0 0 9h4" />
        </svg>
      </button>
      <span class="divider"></span>
      <button
        type="button"
        aria-pressed={status.searching}
        title={`${labels.find} (Ctrl+F)`}
        aria-label={labels.find}
        onclick={() => editor?.find(true)}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <circle cx="8.5" cy="8.5" r="5.8" />
          <path d="m13 13 4.5 4.5" />
        </svg>
        <span class="caption">{labels.find}</span>
      </button>
      <button
        type="button"
        aria-pressed={controller.wrapping}
        title={`${labels.wrap} (Alt+Z)`}
        aria-label={labels.wrap}
        onclick={() => controller.toggleWrap()}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="M2 4h16M2 9h13a3 3 0 0 1 0 6h-5m2.5-2.5L10 15l2.5 2.5M2 15h4" />
        </svg>
        <span class="caption">{labels.wrap}</span>
      </button>
      <span class="spacer"></span>
      {#if status.cursors > 1}
        <span class="cursors">×{status.cursors}</span>
      {/if}
      {#if props.readonly}
        <span class="lock" title={labels.readOnly}>
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <rect x="3.5" y="8.5" width="13" height="9" rx="2" />
            <path d="M6 8V6a4 4 0 0 1 8 0v2" />
          </svg>
          <span class="sr-only">{labels.readOnly}</span>
        </span>
      {/if}
      <button
        type="button"
        class="position"
        title={`${labels.jump} (Ctrl+G)`}
        onclick={() => editor?.jump()}
      >
        <span class="sr-only">{labels.jump}</span>
        <span class="coordinates"
          >{labels.line} {status.line}, {labels.column} {status.column}</span
        >
        <span class="compact">{status.line}:{status.column}</span>
      </button>
      {#if props.eol}
        <span class="eol">{props.eol}</span>
      {/if}
      <label class="language" title={labels.syntax}>
        <select
          aria-label={labels.syntax}
          value={controller.language}
          onchange={(event) => controller.setLanguage(event.currentTarget.value as EditorLanguage)}
        >
          <option value="Text">{labels.text}</option>
          {#each languageNames as name (name)}
            {#if name !== "Text"}
              <option value={name}>{name}</option>
            {/if}
          {/each}
        </select>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3.5 6 4.5 4.5L12.5 6" /></svg>
      </label>
    </div>
  {/if}
</div>

<style>
  .code-editor {
    --editor-font: "Cascadia Mono", Consolas, ui-monospace, monospace;
    --editor-paper: light-dark(#fdfdff, #1a192c);
    container: editor / inline-size;
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: clamp(240px, 42vh, 420px);
    overflow: hidden;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--editor-paper);
    color: var(--text);
  }
  .expanded {
    flex: 1;
    min-height: 0;
    height: auto;
    border: 0;
    border-radius: 0;
  }
  .surface {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  textarea,
  .code {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    min-width: 0;
    border: 0;
    overflow: hidden;
  }
  textarea {
    resize: none;
    overflow: auto;
    padding: 9px 12px;
    font: var(--editor-size) / 1.58 var(--editor-font);
    tab-size: 4;
    background: var(--editor-paper);
    color: var(--text);
  }
  .code:empty {
    display: none;
  }
  .tools,
  .notice {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 34px;
    padding: 3px 6px;
    font-size: 12px;
    font-weight: 650;
    color: var(--text-muted);
    border-top: 1px solid var(--border);
    background: var(--surface-solid);
  }
  .surface:focus-within + .tools {
    border-color: color-mix(in srgb, var(--accent) 36%, var(--border));
  }
  .notice {
    padding: 5px 10px;
    justify-content: space-between;
    color: var(--danger-text);
  }
  button,
  .lock {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    gap: 5px;
    height: 26px;
    min-width: 28px;
    padding: 0 6px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-2);
    outline-offset: -2px;
  }
  button:disabled {
    opacity: 0.4;
  }
  button:enabled:hover,
  .language:where(:hover) {
    color: var(--text);
    background: var(--field);
  }
  button[aria-pressed="true"],
  button[aria-pressed="true"]:hover {
    color: var(--accent-fg);
    background: var(--accent-soft);
  }
  svg {
    width: 16px;
    height: 16px;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linejoin: round;
    stroke-linecap: round;
    fill: none;
  }
  .divider {
    height: 15px;
    margin: 0 3px;
    border-left: 1px solid var(--border);
  }
  .spacer {
    flex: 1;
  }
  .cursors {
    color: var(--accent-fg);
    font-variant-numeric: tabular-nums;
    margin-inline: 5px;
  }
  .position {
    font-variant-numeric: tabular-nums;
  }
  .compact {
    display: none;
  }
  .lock {
    padding: 0;
    min-width: 16px;
  }
  .lock svg {
    width: 13px;
  }
  .eol {
    margin-inline: 5px;
  }
  .language {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    border-radius: 6px;
    color: var(--text-2);
  }
  .language svg {
    position: absolute;
    width: 13px;
    right: 6px;
    pointer-events: none;
  }
  select {
    appearance: none;
    field-sizing: content;
    width: auto;
    min-width: 4.7em;
    max-width: 100%;
    height: 26px;
    padding: 0 23px 0 7px;
    border: 0;
    border-radius: inherit;
    outline-offset: -2px;
    cursor: pointer;
    background: transparent;
    color: inherit;
    font: inherit;
    text-overflow: ellipsis;
  }
  @container editor (max-width: 835px) {
    .caption {
      display: none;
    }
  }
  @container editor (max-width: 670px) {
    .command-label {
      display: none;
    }
  }
  @container editor (max-width: 500px) {
    .eol,
    .coordinates {
      display: none;
    }
    .compact {
      display: inline;
    }
    .language {
      max-width: 36%;
    }
  }
  @container editor (max-width: 345px) {
    .cursors,
    .divider {
      display: none;
    }
    .tools {
      gap: 0;
      padding-inline: 2px;
    }
    button {
      min-width: 25px;
      padding-inline: 4px;
    }
    .language {
      max-width: 32%;
    }
    select {
      min-width: 0;
    }
  }
</style>
