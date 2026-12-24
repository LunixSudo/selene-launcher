<script lang="ts">
  import type { Source } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { catalogs } from "#lib/state/catalogs.svelte.ts";
  import Segmented from "./Segmented.svelte";

  let { value = $bindable(), name }: { value: Source; name: string } = $props();
</script>

{#if catalogs.curseforge}
  <Segmented
    bind:value
    options={[
      { value: "modrinth", label: "Modrinth" },
      { value: "curseforge", label: "CurseForge" },
    ]}
    {name}
    label={t("instance.source")}
  />
{:else}
  <span>Modrinth</span>
{/if}

<style>
  span {
    padding-inline: 8px;
    color: var(--text-2);
    font-weight: 600;
    text-align: center;
  }
</style>
