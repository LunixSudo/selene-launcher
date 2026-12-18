<script lang="ts">
  import type { Source } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import Segmented from "./Segmented.svelte";

  let {
    query = $bindable(),
    source = $bindable(),
    hint,
    maxlength,
  }: {
    query: string;
    source: Source;
    hint: string;
    maxlength?: number;
  } = $props();

  const sources: { value: Source; label: string }[] = [
    { value: "modrinth", label: "Modrinth" },
    { value: "curseforge", label: "CurseForge" },
  ];
</script>

<div class="search-bar">
  <input
    class="search"
    type="search"
    data-search
    bind:value={query}
    aria-label={hint}
    placeholder={hint}
    {maxlength}
    spellcheck="false"
  >
  <Segmented
    bind:value={source}
    options={sources}
    name="catalog-source"
    label={t("instance.source")}
  />
</div>

<style>
  .search-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }

  .search {
    flex: 1;
    min-width: 0;
    height: 40px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    color: var(--text);
    font: inherit;
  }

  .search::placeholder {
    color: var(--text-muted);
  }

  @container (width < 520px) {
    .search-bar {
      flex-wrap: wrap;
    }
    .search {
      flex-basis: 100%;
    }
  }
</style>
