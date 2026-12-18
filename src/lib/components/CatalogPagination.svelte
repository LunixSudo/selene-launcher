<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { nearEnd } from "#lib/near-end.ts";
  import type { CatalogPages } from "#lib/state/catalog-search.svelte.ts";

  let { search }: { search: CatalogPages } = $props();
</script>

{#if search.hasMore && !search.error}
  {#key search.hits.length}
    <div role="status" {@attach nearEnd(() => void search.more())}>
      {#if search.loading}
        {t("instance.loadingMore")}
      {/if}
    </div>
  {/key}
{/if}

<style>
  div {
    min-height: 32px;
    padding-top: 12px;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }
</style>
