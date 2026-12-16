<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { backupFormatter, type WorldListState } from "#lib/state/world-list.svelte.ts";
  import Dialog from "./Dialog.svelte";

  let { list }: { list: WorldListState } = $props();
  const backupDetails = $derived(backupFormatter());
</script>

<Dialog
  bind:open={list.backupsOpen}
  title={t("workbench.backups")}
  width={510}
  onsubmit={() => list.restore()}
>
  {#if list.backupError}
    <p class="error" role="alert">{list.backupError}</p>
  {:else if !list.backups}
    <p role="status">{t("instance.loadingMore")}</p>
  {:else if !list.backups.length}
    <p>{t("worlds.noBackups")}</p>
  {:else}
    <p>{t("worlds.restoreHint")}</p>
    <fieldset disabled={list.working} aria-label={t("workbench.backups")}>
      {#each list.backups as backup (backup.file)}
        <label>
          <input
            type="radio"
            name="backup"
            bind:group={list.file}
            value={backup.file}
            onchange={() => (list.restoreError = "")}
          >
          <span>
            <strong>{backup.file}</strong>
            <small>{backupDetails(backup)}</small>
          </span>
        </label>
      {/each}
    </fieldset>
    {#if list.restoreError}
      <p class="error" role="alert">{list.restoreError}</p>
    {/if}
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => (list.backupsOpen = false)}>{t("project.close")}</button>
    {#if list.backupError}
      <button type="button" class="primary" onclick={() => list.showBackups()}>
        {t("account.retry")}
      </button>
    {:else if list.backups?.length}
      <button type="submit" class="primary" disabled={!list.file || list.working}>
        {list.working ? t("worlds.restoring") : t("worlds.restore")}
      </button>
    {/if}
  {/snippet}
</Dialog>

<style>
  p,
  small {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-2);
  }

  .error {
    color: var(--danger-text);
  }

  fieldset {
    display: grid;
    gap: 4px;
    min-width: 0;
    max-height: min(40vh, 300px);
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    margin: 0;
    padding: 0;
    border: 0;
  }

  label {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-radius: var(--radius-md);
    cursor: pointer;
  }

  label:hover,
  label:focus-within {
    background: var(--field);
  }

  label:has(:checked) {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
  }

  small {
    display: block;
    margin-top: 2px;
    font-variant-numeric: tabular-nums;
  }

  strong {
    display: block;
    overflow-wrap: anywhere;
    font-size: 14px;
  }
</style>
