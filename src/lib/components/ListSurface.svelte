<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { fadePlaceholder, trackPlaceholder } from "#lib/list-motion.ts";

  let {
    pending,
    children,
    placeholder,
  }: { pending: boolean; children: Snippet; placeholder?: Snippet } = $props();
</script>

{#if pending}
  <p class="sr-only" role="status">{t("instance.loadingMore")}</p>
{/if}
<div class="surface" aria-busy={pending}>
  {#if pending}
    <div class="loading" aria-hidden="true" {@attach trackPlaceholder} out:fadePlaceholder>
      {#if placeholder}
        {@render placeholder()}
      {:else}
        <div class="rows pending">
          {#each [8, 12, 10] as width (width)}
            <div class="row-item">
              <span class="row-icon"></span>
              <span class="row-info" style:--width={`${width}em`}></span>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="loaded">{@render children()}</div>
  {/if}
</div>

<style>
  .surface {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: start;
  }

  .loading,
  .loaded {
    grid-area: 1 / 1;
    min-width: 0;
  }

  .loading {
    overflow: clip;
    pointer-events: none;
  }

  :global(:root[data-motion="on"]) .loading {
    animation: load-in 165ms ease-in-out 120ms backwards;
  }

  :global(:root[data-motion="on"]) .loaded {
    transition: opacity 140ms ease-out;
  }

  :global(:root[data-motion="on"]) .surface:has(> .loading) > .loaded {
    opacity: 0;
    visibility: hidden;
    transition: none;

    :global(.reveal-rows > li) {
      animation-play-state: paused;
    }
  }

  @keyframes load-in {
    from {
      opacity: 0;
    }
  }

  .row-info {
    gap: 8px;
  }

  .row-info::before,
  .row-info::after {
    content: "";
    width: min(80%, var(--width));
    height: 10px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--text-2) 12%, transparent);
  }

  .row-info::after {
    width: 5em;
    height: 8px;
    opacity: 0.7;
  }
</style>
