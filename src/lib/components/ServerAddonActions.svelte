<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import type { Addon } from "#lib/local-servers.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import TrashButton from "./TrashButton.svelte";

  let {
    details,
    file,
    title,
    locked,
  }: {
    details: ServerDetails;
    file: Addon;
    title: string;
    locked: boolean;
  } = $props();
  const info = $derived(details.byHash.get(file.sha1));
</script>

{#if file.enabled && info?.update}
  <button
    type="button"
    class="pill-button update"
    disabled={locked || details.checking}
    aria-label={`${t("modpacks.update")} · ${title}`}
    title={info.update.label}
    onclick={() => details.updateAddons([file])}
  >
    {details.updating === file.name ? s("busy") : t("modpacks.update")}
  </button>
{/if}
<input
  type="checkbox"
  class="switch"
  title={file.enabled ? s("enabled") : s("disabled")}
  checked={file.enabled}
  disabled={locked}
  aria-label={title}
  onchange={() => details.toggleAddon(file)}
>
<TrashButton
  label={`${t("instance.remove")} · ${title}`}
  disabled={locked}
  onclick={() => details.askRemove(file)}
/>

<style>
  .switch:disabled {
    cursor: default;
  }
  .update {
    color: var(--accent-fg);
  }
  @container addons (max-width: 500px) {
    .update {
      font-size: 12px;
    }
  }
</style>
