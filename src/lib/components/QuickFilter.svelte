<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";

  let { query = $bindable(), label }: { query: string; label: string } = $props();
</script>

<label class="filter">
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.search} /></svg>
  <input
    type="search"
    data-search
    bind:value={query}
    placeholder={t("content.search")}
    aria-label={`${t("content.search")} · ${label}`}
    aria-keyshortcuts="Control+F"
    spellcheck="false"
  >
</label>

<style>
  .filter {
    position: relative;
    flex: 1 1 108px;
    width: 108px;
    max-width: 340px;
    margin-right: auto;
  }

  .filter svg {
    position: absolute;
    top: 50%;
    left: 10px;
    width: 16px;
    height: 16px;
    transform: translateY(-50%);
    fill: none;
    stroke: var(--text-2);
    stroke-linecap: round;
    stroke-width: 1.8;
    pointer-events: none;
  }

  .filter input {
    width: 100%;
    height: 38px;
    padding: 0 8px 0 32px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    color: var(--text);
    font: inherit;
  }

  .filter input::placeholder {
    color: var(--text-muted);
  }
</style>
