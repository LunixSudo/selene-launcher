<script lang="ts">
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";

  const imports = library.imports;
  const count = $derived(imports.pending.size);
</script>

{#if count}
  <p class="progress" role="status">
    {t("instances.importing")}
    {#if count > 1}
      <strong>× {count}</strong>
    {/if}
  </p>
{/if}

{#if imports.failures.length}
  <div class="import-errors" role="alert">
    <ul>
      {#each imports.failures as failure (failure)}
        <li>
          <strong {@attach overflowTooltip(failure.title)}>{failure.title}</strong>
          <span>{describeError(failure.error)}</span>
        </li>
      {/each}
    </ul>
    <button type="button" class="pill-button" onclick={() => (imports.failures = [])}>
      {t("account.dismiss")}
    </button>
  </div>
{/if}

<style>
  .progress {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
  }

  .import-errors {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    color: var(--danger-text);
    font-size: 13px;
    line-height: 1.4;
  }

  button {
    color: var(--text-2);
  }

  ul {
    flex: 1;
    min-width: 0;
    max-height: 18vh;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding-block: 4px;
    overflow-wrap: anywhere;
  }

  li strong {
    flex: none;
    max-width: 36%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
