<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import type { World } from "#lib/api.ts";
  import { coverOf, ICONS } from "#lib/appearance.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { settle } from "#lib/settle.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { WorldListState, worldDetails, worldTitle } from "#lib/state/world-list.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Dialog from "./Dialog.svelte";
  import WorldBackups from "./WorldBackups.svelte";

  let { instanceId }: { instanceId: string } = $props();

  const MODE_ICONS: Record<NonNullable<World["gameMode"]>, string> = {
    survival: "sword",
    creative: "cube",
    adventure: "mountain",
    spectator: "star",
    hardcore: "heart",
  };

  const status = $derived(library.launches[instanceId]?.status);
  const busy = $derived(status !== undefined && status !== "failed");
  const list = $derived(new WorldListState(instanceId, busy));

  $effect(() => list.connect());
</script>

<div class="toolbar">
  {#if list.notice}
    <span class="notice" role="status">{list.notice}</span>
  {/if}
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

{#if list.loadError}
  <div class="toolbar">
    <p class="notice error" role="alert">{list.loadError}</p>
    <button type="button" class="pill-button" onclick={() => list.load()}>
      {t("account.retry")}
    </button>
  </div>
{:else if !list.worlds}
  <p class="notice" role="status">{t("instance.loadingMore")}</p>
{:else if list.worlds.length === 0}
  <div class="empty-state">
    <h3>{t("worlds.empty")}</h3>
    <p>{t("worlds.emptyHint")}</p>
  </div>
{:else}
  <ul class="rows" {@attach settle}>
    {#each list.worlds as world (world.folder)}
      {@const details = worldDetails(world)}
      <li class="row-item">
        {#if world.icon}
          <img class="row-icon" src={convertFileSrc(world.icon)} alt="">
        {:else}
          <!-- The game saves a picture once the world has been played and left. -->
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
          <span class="row-title" {@attach tooltip(worldTitle(world))}>{world.name}</span>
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

{#key list}
  {#if list.deleting}
    {@const world = list.deleting}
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
    onsubmit={() => list.rename()}
  >
    <label class="form-field">
      <span>{t("worlds.name")}</span>
      <input
        bind:value={list.newName}
        disabled={list.working}
        required
        maxlength="64"
        spellcheck="false"
      >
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
  .rows {
    background: var(--surface-strong);
    backdrop-filter: none;
  }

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
