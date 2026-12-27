<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import type { World } from "#lib/api.ts";
  import { coverOf, ICONS } from "#lib/appearance.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { imageReady } from "#lib/list-motion.ts";
  import type { InstanceWorlds } from "#lib/state/instance-worlds.svelte.ts";
  import { filesBusy } from "#lib/state/instances.svelte.ts";
  import { WorldListState, worldDetails, worldTitle } from "#lib/state/world-list.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Dialog from "./Dialog.svelte";
  import ListSurface from "./ListSurface.svelte";
  import WorldBackups from "./WorldBackups.svelte";

  let { worlds }: { worlds: InstanceWorlds } = $props();

  const MODE_ICONS: Record<NonNullable<World["gameMode"]>, keyof typeof ICONS> = {
    survival: "sword",
    creative: "cube",
    adventure: "mountain",
    spectator: "star",
    hardcore: "heart",
  };

  const busy = $derived(filesBusy(worlds.instanceId));
  const list = $derived(new WorldListState(worlds, busy));

  $effect(() => list.connect());
</script>

<div class="toolbar">
  {#if list.notice}
    <span class="notice" role="status">{list.notice}</span>
  {/if}
  <button
    type="button"
    class="pill-button"
    disabled={list.working || (!list.worlds && !list.loadError)}
    onclick={() => list.load()}
  >
    {t(list.loadError ? "account.retry" : "servers.reload")}
  </button>
  <button
    type="button"
    class="pill-button"
    disabled={busy || list.working}
    onclick={() => list.showBackups()}
  >
    {t("workbench.backups")}
  </button>
</div>

{#if list.error}
  <p class="notice error" role="alert">{list.error}</p>
{/if}

<ListSurface pending={!list.worlds && !list.loadError}>
  {#if list.loadError}
    <p class="notice error" role="alert">{list.loadError}</p>
  {:else if list.worlds?.length === 0}
    <div class="empty-state">
      <h3>{t("worlds.empty")}</h3>
      <p>{t("worlds.emptyHint")}</p>
    </div>
  {:else}
    <ul class="rows reveal-rows">
      {#each list.worlds ?? [] as world (world.folder)}
        {const details = $derived(worldDetails(world))}
        <li class="row-item">
          {#if world.icon}
            <img
              class="row-icon fade-image"
              src={convertFileSrc(world.icon)}
              alt=""
              onload={imageReady}
            >
          {:else}
            <!-- Minecraft saves the world thumbnail after the player exits the world. -->
            <span
              class="row-icon placeholder"
              style:background={coverOf(world.folder, null)}
              aria-hidden="true"
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d={ICONS[MODE_ICONS[world.gameMode ?? "survival"]]} />
              </svg>
            </span>
          {/if}
          <div class="row-info">
            <span
              class="row-title"
              {@attach world.name === world.folder
                ? overflowTooltip(world.name)
                : tooltip(worldTitle(world))}
              >{world.name}</span
            >
            {#if world.folder !== world.name || details}
              <span class="row-meta">
                {#if world.folder !== world.name}
                  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
                  {world.folder}{details ? " · " : ""}
                {/if}
                {details}
              </span>
            {/if}
          </div>
          <button
            type="button"
            class="icon-button"
            {@attach tooltip(t("worlds.rename"))}
            aria-label={t("worlds.rename")}
            disabled={busy || list.working}
            onclick={() => list.askRename(world)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.edit} /></svg>
          </button>
          <button
            type="button"
            class="icon-button"
            {@attach tooltip(t("worlds.openFolder"))}
            aria-label={t("worlds.openFolder")}
            onclick={() => list.openFolder(world)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
          </button>
          <button
            type="button"
            class="icon-button"
            {@attach tooltip(t("worlds.backup"))}
            aria-label={t("worlds.backup")}
            disabled={busy || list.working}
            onclick={() => list.backUp(world)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.backup} /></svg>
          </button>
          <button
            type="button"
            class="icon-button danger"
            {@attach tooltip(t("worlds.delete"))}
            aria-label={t("worlds.delete")}
            disabled={busy || list.working}
            onclick={() => list.askDelete(world)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.delete} /></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</ListSurface>

{#key list}
  {#if list.deleting}
    {const world = $derived(list.deleting)}
    <ConfirmDialog
      bind:open={list.confirming}
      title={t("worlds.deleteTitle", { name: worldTitle(world) })}
      message={t("worlds.deleteMessage")}
      confirmLabel={t("worlds.delete")}
      onconfirm={() => list.remove(world)}
    />
  {/if}

  <Dialog
    bind:open={list.renameOpen}
    title={t("worlds.renameTitle")}
    busy={list.working}
    onsubmit={() => list.rename()}
  >
    <label class="form-field">
      <span>{t("worlds.name")}</span>
      <input bind:value={list.newName} required maxlength="64" spellcheck="false">
    </label>
    {#if list.renameError}
      <p class="error" role="alert">{list.renameError}</p>
    {/if}

    {#snippet actions()}
      <button type="button" onclick={() => (list.renameOpen = false)}>{t("create.cancel")}</button>
      <button type="submit" class="primary" disabled={list.working || !list.newName.trim()}>
        {t("servers.save")}
      </button>
    {/snippet}
  </Dialog>

  <WorldBackups {list} />
{/key}

<style>
  .row-item {
    gap: 8px;
    padding: 10px 12px;
  }

  .row-info {
    gap: 2px;
    margin-left: 6px;
  }

  .row-meta {
    color: var(--text-2);
  }

  .row-item:focus-within {
    background: var(--field);
  }

  .toolbar .pill-button {
    background: var(--surface-strong);
  }

  .row-meta svg {
    margin-right: 4px;
    width: 13px;
    height: 13px;
    vertical-align: -2px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
  }

  .placeholder {
    display: grid;
    place-items: center;
  }

  .placeholder svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: #ffffff;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .error {
    margin-block: 0;
    color: var(--danger-text);
    font-size: 13px;
  }
</style>
