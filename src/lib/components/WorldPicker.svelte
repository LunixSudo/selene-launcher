<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import type { InstanceWorlds } from "#lib/state/instance-worlds.svelte.ts";
  import Select from "./Select.svelte";

  let { worlds }: { worlds: InstanceWorlds } = $props();
  const id = $props.id();
</script>

{#if worlds.error}
  <div class="picker" role="alert">
    <span class="error">{worlds.error}</span>
    <button class="pill-button" type="button" onclick={() => worlds.load()}>
      {t("account.retry")}
    </button>
  </div>
{:else if !worlds.options}
  <p class="hint" role="status">{t("instance.loadingMore")}</p>
{:else if worlds.options.length === 0}
  <p class="hint reveal">{t("content.noWorlds")}</p>
{:else}
  <div class="picker reveal">
    <label for={id}>{t("content.world")}</label>
    <div class="select">
      <Select
        {id}
        bind:value={() => worlds.dataPackFolder ?? "", (folder) => worlds.selectDataPack(folder)}
        options={worlds.options}
        placeholder={t("content.chooseWorld")}
      />
    </div>
  </div>
{/if}

<style>
  .picker {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
    color: var(--text-muted);
    font-size: 13px;
  }

  .select {
    width: 260px;
  }

  .hint {
    margin: 0 0 12px;
    color: var(--text-muted);
    font-size: 13px;
  }
</style>
