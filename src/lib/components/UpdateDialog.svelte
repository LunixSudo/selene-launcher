<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { installUpdate, launcherUpdate, updateLabel } from "#lib/state/update.svelte.ts";
  import Dialog from "./Dialog.svelte";

  const offer = $derived(launcherUpdate.available);
</script>

{#if offer}
  <Dialog
    bind:open={launcherUpdate.open}
    title={`Selene Launcher ${offer.version}`}
    width={500}
    busy={launcherUpdate.installing}
    onsubmit={installUpdate}
  >
    {#if offer.notes.trim()}
      <div class="notes">{offer.notes.trim()}</div>
    {/if}
    <p>{t(offer.portable ? "update.portableHint" : "update.installHint")}</p>
    {#if launcherUpdate.error}
      <p class="error" role="alert">{launcherUpdate.error}</p>
    {/if}

    {#snippet actions()}
      <button type="button" onclick={() => (launcherUpdate.open = false)}>
        {t("create.cancel")}
      </button>
      <button type="submit" class="primary">{updateLabel(offer)}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .notes {
    max-height: 34dvh;
    overflow-y: auto;
    white-space: pre-wrap;
    user-select: text;
    line-height: 1.5;
  }

  p {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.5;
  }

  .error {
    color: var(--danger-text);
  }
</style>
