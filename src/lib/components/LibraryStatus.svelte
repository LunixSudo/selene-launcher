<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { library, loadInstances } from "#lib/state/instances.svelte.ts";

  const pending = $derived(!library.loaded || library.loading);
</script>

{#if !library.loaded}
  <p class="notice reveal" role="status" aria-busy="true">{t("instance.loadingMore")}</p>
{:else}
  <div class="notice reveal">
    <span class="error" role="alert">
      {library.loadError ? t(`errors.${library.loadError.kind}`) : t("errors.unknownInstance")}
    </span>
    <button
      type="button"
      class="pill-button"
      disabled={pending}
      aria-busy={pending}
      onclick={loadInstances}
    >
      {t(pending ? "instance.loadingMore" : "account.retry")}
    </button>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    min-height: 54px;
    margin: 0;
    padding: 10px 14px;
    overflow-wrap: anywhere;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    font-size: 13px;
  }

  .error {
    color: var(--danger-text);
  }

  .pill-button {
    margin-left: auto;
  }
</style>
