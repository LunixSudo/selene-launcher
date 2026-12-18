<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
</script>

<p class="sr-only" role="status">{t("instance.loadingMore")}</p>
<div class="catalog-results catalog-pending" aria-hidden="true">
  {#each [1, 2, 3] as row (row)}
    <div class="placeholder"><span></span></div>
  {/each}
</div>

<style>
  .catalog-pending {
    animation: pending-in 160ms 120ms var(--ease) backwards;
  }

  .placeholder {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
  }

  .placeholder::before,
  .placeholder span,
  .placeholder span::after {
    content: "";
    border-radius: 12px;
    background: var(--field);
  }

  .placeholder::before {
    width: 54px;
    height: 54px;
  }

  .placeholder span {
    width: min(30%, 14em);
    height: 12px;
    margin-bottom: 24px;
  }

  .placeholder span::after {
    display: block;
    width: 180%;
    height: 9px;
    transform: translateY(24px);
  }

  @keyframes pending-in {
    from {
      opacity: 0;
    }
  }
</style>
