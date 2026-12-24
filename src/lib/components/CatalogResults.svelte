<script lang="ts">
  import { type Snippet, untrack } from "svelte";
  import type { CatalogHit } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { fitCatalog } from "#lib/list-motion.ts";
  import { nearEnd, scrollParent } from "#lib/near-end.ts";
  import { type CatalogPages, projectKey } from "#lib/state/catalog-search.svelte.ts";
  import ListSurface from "./ListSurface.svelte";

  let {
    search,
    row,
    active = true,
  }: { search: CatalogPages; row: Snippet<[CatalogHit]>; active?: boolean } = $props();
  const waiting = $derived(search.loading && !search.hits.length);

  function rememberPosition(list: HTMLElement) {
    const pane = scrollParent(list);
    if (!pane) return;
    const { position } = search;
    let resize: ResizeObserver | undefined;
    let placed = 0;
    const stop = () => {
      resize?.disconnect();
      resize = undefined;
    };
    const restore = () => {
      if (!pane.clientHeight) return;
      pane.scrollTop = position.top;
      placed = pane.scrollTop;
      if (placed + 1 >= position.top || !search.canRestoreMore) {
        position.top = placed;
        stop();
      }
    };
    if (position.top > 0) {
      resize = new ResizeObserver(restore);
      resize.observe(list);
      untrack(restore);
    } else {
      pane.scrollTop = 0;
    }
    const save = () => {
      if (!pane.clientHeight || (resize && pane.scrollTop === placed)) return;
      if (resize) stop();
      position.top = pane.scrollTop;
    };
    pane.addEventListener("scroll", save, { passive: true });
    return () => {
      stop();
      pane.removeEventListener("scroll", save);
    };
  }
</script>

<div class="results" aria-busy={search.loading} {@attach fitCatalog}>
  <ListSurface pending={waiting}>
    {#snippet placeholder()}
      <div class="catalog-pending">
        {#each [68, 87, 74, 62, 81, 67, 76, 82, 71, 65, 78, 64] as width (width)}
          <div class="placeholder" style:--width={`${width}%`}>
            <span></span>
          </div>
        {/each}
      </div>
    {/snippet}
    {#if search.hits.length}
      {#key search.listKey}
        <ul class="catalog-results reveal-rows" {@attach rememberPosition}>
          {#each search.hits as hit (projectKey(hit))}
            {@render row(hit)}
          {/each}
        </ul>
      {/key}
    {/if}
    {#if search.error}
      <div class="status reveal">
        <p class="error" role="alert">{search.error}</p>
        <button type="button" class="pill-button" onclick={() => search.retry()}>
          {t("account.retry")}
        </button>
      </div>
    {:else if !search.hits.length}
      <p class="status" role="status">{t("instance.nothingFound")}</p>
    {/if}
  </ListSurface>
</div>
{#if active && search.hasMore && !search.error}
  {#key search.hits}
    <div class="more" role="status" {@attach nearEnd(() => void search.more())}>
      {#if search.loading}
        {t("instance.loadingMore")}
      {/if}
    </div>
  {/key}
{/if}

<style>
  .results {
    position: relative;
    isolation: isolate;
    container-type: inline-size;
  }

  .results::before {
    content: "";
    position: absolute;
    z-index: -1;
    inset: 0;
    pointer-events: none;
    border-radius: var(--radius-lg);
    background: var(--panel-bg);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  :global(:root[data-motion="on"]) .results::before {
    transition:
      background-color 240ms cubic-bezier(0.28, 0.08, 0.24, 1),
      box-shadow 240ms var(--ease);

    @starting-style {
      background-color: transparent;
      box-shadow: none;
    }
  }

  .catalog-pending {
    max-height: inherit;
    overflow: clip;
    mask-image: linear-gradient(black calc(100% - 28px), transparent);
  }

  .catalog-results {
    --row-timing: 330ms cubic-bezier(0.32, 0.06, 0.22, 1);
    --row-offset: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .status {
    display: grid;
    justify-items: center;
    gap: 12px;
    margin: 0;
    padding: 32px 16px;
    color: var(--text-2);
    text-align: center;
    overflow-wrap: anywhere;
  }

  .error {
    margin: 0;
    color: var(--danger-text);
  }

  .more {
    min-height: 32px;
    padding-top: 12px;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }

  .placeholder {
    display: grid;
    grid-template-columns: 54px 1fr min(10em, 26%);
    align-items: center;
    gap: 16px;
    min-height: 92px;
    padding: 14px 16px;
    color: color-mix(in srgb, var(--text-2) 12%, transparent);
  }

  .placeholder + .placeholder {
    border-top: 1px solid var(--border);
  }

  .placeholder::before,
  .placeholder::after {
    content: "";
    border-radius: 12px;
    height: 54px;
    background: currentColor;
  }

  .placeholder::after {
    height: 34px;
    opacity: 0.72;
  }

  span,
  span::before,
  span::after {
    display: block;
    height: 9px;
    border-radius: 6px;
    background: currentColor;
  }

  span {
    width: var(--width);
  }

  span::before,
  span::after {
    content: "";
    width: min(52%, 10rem);
  }

  span::before {
    height: 12px;
    transform: translateY(-23px);
  }

  span::after {
    width: min(62%, 12rem);
    opacity: 0.6;
    transform: translateY(9px);
  }
  @container (max-width: 860px) {
    .placeholder {
      min-height: 110px;
    }

    span {
      transform: translateY(-9px);
      box-shadow: 0 18px currentColor;
    }

    span::after {
      transform: translateY(28px);
    }
  }
</style>
