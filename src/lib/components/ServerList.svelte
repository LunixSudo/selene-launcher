<script lang="ts">
  import { coverOf } from "#lib/appearance.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { imageReady } from "#lib/list-motion.ts";
  import { filesBusy, play } from "#lib/state/instances.svelte.ts";
  import { ServerListState } from "#lib/state/server-list.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import Dialog from "./Dialog.svelte";
  import ListSurface from "./ListSurface.svelte";

  let { instanceId }: { instanceId: string } = $props();

  const id = $props.id();
  const busy = $derived(filesBusy(instanceId));
  const list = $derived(new ServerListState(instanceId, busy));

  $effect(() => list.connect());
</script>

<div class="toolbar">
  {#if list.error && !list.open}
    <p class="error" role="alert">{list.error}</p>
    <button type="button" class="pill-button" onclick={() => list.load()}>
      {list.servers ? t("servers.reload") : t("account.retry")}
    </button>
  {/if}
  <button
    type="button"
    class="pill-button"
    disabled={!list.canChange}
    onclick={() => list.show("add")}
  >
    {t("servers.add")}
  </button>
</div>

<ListSurface pending={!list.servers && !list.error}>
  {#if list.servers?.length === 0}
    <div class="empty-state">
      <h3>{t("servers.empty")}</h3>
      <p>{t("servers.emptyHint")}</p>
    </div>
  {:else if list.servers}
    <ul class="rows reveal-rows">
      {#each list.servers as server, index (server)}
        {const description = $derived(`${id}-${index}`)}
        <li class="row-item">
          <span
            class="row-icon"
            style:background={coverOf(server.address, null)}
            aria-hidden="true"
          >
            {#if server.icon}
              <img
                class="fade-image"
                src="data:image/png;base64,{server.icon}"
                onload={imageReady}
                alt=""
                onerror={(event) => event.currentTarget.setAttribute("hidden", "")}
              >
            {/if}
          </span>
          <div class="row-info" id={description}>
            <span class="row-title" {@attach overflowTooltip(server.name)}>{server.name}</span>
            <span class="row-meta" {@attach overflowTooltip(server.address)}>{server.address}</span>
          </div>
          <button
            type="button"
            class="icon-button"
            {@attach tooltip(t("servers.edit"))}
            aria-label={t("servers.edit")}
            aria-describedby={description}
            disabled={!list.canChange}
            onclick={() => list.show("edit", server)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.edit} /></svg>
          </button>
          <button
            type="button"
            class="icon-button danger"
            {@attach tooltip(t("servers.remove"))}
            aria-label={t("servers.remove")}
            aria-describedby={description}
            disabled={!list.canChange}
            onclick={() => list.show("remove", server)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.delete} /></svg>
          </button>
          <button
            type="button"
            class="pill-button primary"
            aria-describedby={description}
            disabled={!list.canChange}
            onclick={() => play(instanceId, server.address)}
          >
            {t("servers.join")}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</ListSurface>

{#key list}
  {const removing = $derived(list.action === "remove")}
  <Dialog
    bind:open={list.open}
    title={list.action === "remove"
      ? t("delete.title", { name: list.name })
      : t(`servers.${list.action}`)}
    onsubmit={() => list.submit()}
  >
    {#if removing}
      <p class="address">{list.address}</p>
    {:else}
      <label class="form-field">
        <span>{t("servers.name")}</span>
        <input
          bind:value={list.name}
          maxlength="64"
          placeholder={t("servers.namePlaceholder")}
          readonly={!list.canChange}
        >
      </label>
      <label class="form-field">
        <span>{t("servers.address")}</span>
        <input
          bind:value={list.address}
          required
          spellcheck="false"
          placeholder="play.example.com"
          readonly={!list.canChange}
        >
      </label>
    {/if}
    {#if list.open && list.error}
      <p class="error" role="alert">{list.error}</p>
    {/if}

    {#snippet actions()}
      <button type="button" disabled={list.saving} onclick={() => (list.open = false)}>
        {t("create.cancel")}
      </button>
      {#if list.changed}
        <button type="button" class="primary" onclick={() => list.load()}>
          {t("servers.reload")}
        </button>
      {:else}
        <button
          type="submit"
          class={removing ? "danger" : "primary"}
          disabled={!list.canChange || (!removing && !list.address.trim())}
        >
          {removing ? t("servers.remove") : t("servers.save")}
        </button>
      {/if}
    {/snippet}
  </Dialog>
{/key}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .toolbar {
    flex-wrap: wrap;
  }

  .toolbar p {
    flex: 1 1 200px;
  }

  .row-item:focus-within {
    background: var(--field);
  }

  .row-icon img {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    background: var(--surface-solid);
  }

  .row-meta,
  .address {
    color: var(--text-2);
    user-select: text;
  }

  .error {
    color: var(--danger-text);
  }
</style>
