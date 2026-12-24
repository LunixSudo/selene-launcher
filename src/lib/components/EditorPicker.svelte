<script lang="ts">
  import { onMount } from "svelte";
  import { openModal } from "#lib/dialog.ts";
  import { editorText } from "#lib/i18n/editor.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { EditorPicker, type PickerOptions } from "#lib/state/editor-picker.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import EditorIcon, { fileIcon } from "./EditorIcon.svelte";

  let props: PickerOptions = $props();
  const picker = new EditorPicker(() => props);
  const list = $props.id();
  let dialog: HTMLDialogElement;
  let field: HTMLInputElement;

  onMount(() => {
    openModal(dialog);
    field.focus();
    return () => dialog.close();
  });

  function reveal(node: HTMLElement) {
    node.scrollIntoView({ block: "nearest" });
  }
</script>

<dialog bind:this={dialog} aria-label={props.label} oncancel={props.dismiss}>
  <header>
    <EditorIcon name={props.files ? "find" : "commands"} size={19} />
    <input
      bind:this={field}
      value={picker.query}
      oninput={(event) => picker.type(event.currentTarget.value)}
      onkeydown={picker.navigate}
      role="combobox"
      aria-label={props.label}
      aria-expanded="true"
      aria-controls={list}
      aria-autocomplete="list"
      aria-activedescendant={picker.results.length ? `${list}-${picker.index}` : undefined}
      placeholder={props.label}
      autocomplete="off"
      spellcheck="false"
    >
    <button type="button" aria-label={t("window.close")} onclick={props.dismiss}>
      <EditorIcon name="close" />
    </button>
  </header>
  {#if props.error}
    <p role="alert">
      {props.error} <button type="button" onclick={props.retry}>{t("account.retry")}</button>
    </p>
  {:else if props.loading}
    <p role="status">{t("instance.loadingMore")}</p>
  {:else if props.limited}
    <p role="status">{editorText().limited}</p>
  {/if}
  <div class="list" id={list} role="listbox" aria-label={props.label}>
    {#each picker.results as item, i (item.value)}
      {const active = $derived(i === picker.index)}
      <button
        type="button"
        id={`${list}-${i}`}
        role="option"
        aria-selected={active}
        tabindex="-1"
        {@attach props.files && item.value !== item.label
          ? tooltip(item.value)
          : overflowTooltip(item.label)}
        onclick={() => props.select(item.value)}
        {@attach active ? reveal : undefined}
      >
        {#if props.files}
          <EditorIcon name={fileIcon(item.value)} />
        {/if}
        <span>{item.label}</span>
        {#if item.detail}
          <small>{item.detail}</small>
        {/if}
        {#if item.shortcut}
          <kbd>{item.shortcut}</kbd>
        {/if}
      </button>
    {/each}
  </div>
  {#if !picker.results.length && !props.loading && !props.error}
    <p role="status">{editorText().noMatches}</p>
  {/if}
</dialog>

<style>
  dialog {
    width: min(570px, calc(100vw - 42px));
    margin: min(12vh, 105px) auto auto;
    padding: 0;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    color: var(--text);
    background: var(--surface-solid);
    box-shadow: 0 18px 62px rgb(0 0 0 / 28%);
    overflow: hidden;
  }
  header,
  button {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  header {
    padding: 8px 10px 8px 16px;
    color: var(--accent-fg);
    border-bottom: 1px solid var(--border);
  }
  input {
    flex: 1;
    min-width: 0;
    color: var(--text);
    background: transparent;
    border: none;
    outline: none;
    font: 650 15px var(--font-sans);
  }
  header:focus-within {
    border-color: var(--accent);
  }
  .list {
    max-height: min(50vh, 352px);
    overflow: auto;
    overscroll-behavior: contain;
    padding: 6px;
  }
  @supports (height: round(down, 50vh, 34px)) {
    .list {
      max-height: calc(round(down, min(50vh, 340px), 34px) + 12px);
    }
  }
  .list:empty {
    padding: 0;
  }
  button {
    border: 0;
    color: var(--text-2);
    background: transparent;
    padding: 7px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    text-align: left;
  }
  p button {
    display: inline-flex;
    color: var(--accent-fg);
  }
  .list button {
    width: 100%;
    padding: 8px 10px;
    line-height: 18px;
  }
  button:hover {
    background: var(--field);
  }
  button[aria-selected="true"] {
    color: var(--accent-fg);
    background: var(--accent-soft);
  }
  span,
  small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  span {
    font-weight: 720;
    color: var(--text);
  }
  small {
    flex: 1;
    min-width: 0;
    color: var(--text-2);
    font-size: 12px;
    direction: rtl;
    text-align: left;
  }
  kbd {
    margin-inline-start: auto;
    font: 650 12px var(--font-sans);
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
  }
  p {
    margin: 0;
    padding: 12px 16px;
    color: var(--text-2);
    font-size: 13px;
  }
</style>
