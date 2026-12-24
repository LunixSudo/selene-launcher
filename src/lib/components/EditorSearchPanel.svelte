<script lang="ts">
  import { editorText } from "#lib/i18n/editor.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { fold } from "#lib/list-motion.ts";
  import type { EditorSearch } from "#lib/state/editor-search.svelte.ts";

  let { controls }: { controls: EditorSearch } = $props();
  const labels = $derived(editorText());
  const modifiers = $derived([
    { key: "caseSensitive", title: labels.case, symbol: "Aa" },
    { key: "wholeWord", title: labels.word, symbol: "ab" },
    { key: "regexp", title: labels.regex, symbol: ".*" },
  ] as const);
  const query = $derived(controls.query);
  const empty = $derived(!query.valid || controls.count === "0");
  const results = $derived(
    !query.search
      ? ""
      : !query.valid
        ? labels.invalid
        : controls.count === "0"
          ? labels.noMatches
          : controls.count,
  );

  function enter(event: KeyboardEvent, replace: boolean) {
    if (event.key !== "Enter" || event.isComposing) return;
    event.preventDefault();
    if (replace) controls.replace(false);
    else controls.move(event.shiftKey);
  }
</script>

<search class="search-panel" aria-label={labels.find}>
  <div class="row">
    {#if controls.writable}
      <button
        type="button"
        class="icon"
        title={`${labels.replace} (Ctrl+H)`}
        aria-label={labels.replace}
        aria-expanded={controls.replacing}
        onclick={() => (controls.replacing = !controls.replacing)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3 5 5-5 5" /></svg>
      </button>
    {/if}
    <div class="field">
      <input
        name="search"
        type="text"
        spellcheck="false"
        autocomplete="off"
        autocapitalize="off"
        value={query.search}
        placeholder={labels.find}
        aria-label={labels.find}
        aria-invalid={!!query.search && !query.valid}
        oninput={(event) => controls.update({ search: event.currentTarget.value })}
        onkeydown={(event) => enter(event, false)}
      >
      <div class="modifiers">
        {#each modifiers as option (option.key)}
          <button
            type="button"
            title={option.title}
            aria-label={option.title}
            aria-pressed={query[option.key]}
            class={{ word: option.key === "wholeWord" }}
            onclick={() => controls.update({ [option.key]: !query[option.key] })}
          >
            {option.symbol}
          </button>
        {/each}
      </div>
    </div>
    <div class="actions">
      <output class={{ empty }}>{results}</output>
      <button
        type="button"
        class="icon"
        title={`${labels.previous} (Shift+F3)`}
        aria-label={labels.previous}
        disabled={empty}
        onclick={() => controls.move(true)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 14V2m-5 5 5-5 5 5" /></svg>
      </button>
      <button
        type="button"
        class="icon"
        title={`${labels.next} (F3)`}
        aria-label={labels.next}
        disabled={empty}
        onclick={() => controls.move(false)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2v12m-5-5 5 5 5-5" /></svg>
      </button>
      <button
        type="button"
        class="icon"
        title={`${t("window.close")} (Esc)`}
        aria-label={t("window.close")}
        onclick={() => controls.close()}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3 3 10 10M13 3 3 13" /></svg>
      </button>
    </div>
  </div>
  {#if controls.writable && controls.replacing}
    <div class="row replacement" transition:fold>
      <div class="field">
        <input
          name="replace"
          type="text"
          spellcheck="false"
          autocomplete="off"
          autocapitalize="off"
          value={query.replace}
          placeholder={labels.replace}
          aria-label={labels.replace}
          oninput={(event) => controls.update({ replace: event.currentTarget.value })}
          onkeydown={(event) => enter(event, true)}
        >
      </div>
      <div class="actions">
        <button type="button" disabled={empty} onclick={() => controls.replace(false)}>
          {labels.replace}
        </button>
        <button type="button" disabled={empty} onclick={() => controls.replace(true)}>
          {labels.all}
        </button>
      </div>
    </div>
  {/if}
</search>

<style>
  .search-panel {
    display: grid;
    padding: 6px;
    font: 650 12px / 1.3 var(--font-sans);
    color: var(--text-2);
    background: var(--surface-solid);
  }
  .row,
  .actions,
  .field,
  .modifiers {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .row {
    gap: 4px;
    flex-wrap: wrap;
  }
  .field {
    flex: 1 1 168px;
    max-width: 540px;
    padding-right: 2px;
    border-radius: 7px;
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .field:focus-within {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border: 0;
    outline: none;
    color: var(--text);
    background: transparent;
    font: 13px var(--editor-font);
  }
  input::placeholder {
    color: var(--text-muted);
  }
  .actions {
    gap: 2px;
  }
  button {
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 6px;
    background: transparent;
    padding: 4px 8px;
    min-height: 26px;
    outline-offset: -2px;
  }
  button:where(:hover:enabled) {
    background: var(--field);
    color: var(--text);
  }
  button:disabled {
    opacity: 0.45;
  }
  .icon {
    width: 26px;
    padding: 0;
  }
  svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.6;
  }
  [aria-expanded] svg {
    transition: transform 165ms var(--ease);
  }
  [aria-expanded="true"] svg {
    transform: rotate(90deg);
  }
  .modifiers button {
    width: 26px;
    padding: 0;
    font: 650 12px var(--editor-font);
  }
  .word {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .modifiers [aria-pressed="true"] {
    background: var(--accent-soft);
    color: var(--accent-fg);
  }
  output {
    min-width: 76px;
    padding: 0 4px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .empty {
    color: var(--danger-text);
  }
  .replacement {
    margin-top: 5px;
    padding-left: 30px;
  }
  .replacement button {
    background: var(--field);
  }
  .replacement button:hover:enabled {
    background: var(--accent-soft);
  }
  @container editor (max-width: 435px) {
    .actions {
      margin-left: auto;
    }
    .replacement {
      padding-left: 0;
    }
    .field {
      flex-basis: calc(100% - 34px);
    }
  }
</style>
