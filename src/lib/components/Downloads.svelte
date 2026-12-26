<script lang="ts">
  import { coverOf } from "#lib/appearance.ts";
  import DisplayName from "#lib/components/DisplayName.svelte";
  import GameTransfer from "#lib/components/GameTransfer.svelte";
  import MoonPhase from "#lib/components/MoonPhase.svelte";
  import ServerProgress from "#lib/components/ServerProgress.svelte";
  import { describeError } from "#lib/errors.ts";
  import { instanceHref } from "#lib/history.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { popup } from "#lib/popup.ts";
  import { catalogs } from "#lib/state/catalog-sessions.svelte.ts";
  import {
    activity,
    cancelStart,
    downloadFailures,
    downloadItems,
    filesBusy,
    library,
    prepare,
  } from "#lib/state/instances.svelte.ts";
  import { installHref, serverLibrary } from "#lib/state/server-library.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  let open = $state(false);
  let button: HTMLButtonElement;
  let root: HTMLDivElement;

  $effect(() => {
    if (!open) return;
    const leave = (event: FocusEvent) => {
      if (event.target instanceof Node && !root.contains(event.target)) open = false;
    };
    window.addEventListener("focusin", leave);
    return () => window.removeEventListener("focusin", leave);
  });

  const items = $derived(downloadItems());
  const failures = $derived(downloadFailures());
  const active = $derived(items.length > 0 || !!serverLibrary.installing || catalogs.progressing);
  const transfers = $derived(
    items.filter(({ instance }) => !catalogs.active.has(`instance:${instance.id}`)),
  );
  const failed = $derived(
    failures.length > 0 ||
      !!serverLibrary.failure ||
      catalogs.waiting.size > 0 ||
      Array.from(catalogs.active.values()).some(({ queue }) => queue.paused),
  );
  const percent = $derived.by(() => {
    const values = items.map(({ busy }) => busy.percent);
    const server = serverLibrary.installing?.progress.percent;
    if (server != null) values.push(server);
    return values.length
      ? Math.round(values.reduce((sum, value) => sum + value, 0) / values.length)
      : 0;
  });

  function onkeydown(event: KeyboardEvent) {
    if (open && event.key === "Escape") {
      open = false;
      button.focus({ preventScroll: true });
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="downloads" bind:this={root}>
  <button
    bind:this={button}
    aria-haspopup="dialog"
    type="button"
    class={["toggle", { active, failed }]}
    aria-expanded={open}
    aria-label={t("downloads.title")}
    {@attach tooltip(t("downloads.title"))}
    onclick={() => (open = !open)}
  >
    {#if active}
      <MoonPhase {percent} />
    {:else}
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M12 4.5v10M8 10.5l4 4 4-4M5 19.5h14" />
      </svg>
    {/if}
  </button>

  {#if open}
    <div class="outside" aria-hidden="true" onclick={() => (open = false)}></div>
  {/if}
  {#if open}
    <div class="pop" transition:popup role="dialog" aria-label={t("downloads.title")}>
      <h2>{t("downloads.title")}</h2>
      {#if serverLibrary.installing || serverLibrary.failure}
        <div class="item reveal">
          <span class="thumb server">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="3" y="4" width="18" height="6" rx="2" />
              <rect x="3" y="14" width="18" height="6" rx="2" />
              <path d="M7 7h1M7 17h1" />
            </svg>
          </span>
          {#if serverLibrary.installing}
            <ServerProgress installation={serverLibrary.installing} onopen={() => (open = false)} />
          {:else if serverLibrary.failure}
            {const { draft, message } = $derived(serverLibrary.failure)}
            <div class="info">
              <a href={installHref(draft)} onclick={() => (open = false)}
                ><DisplayName name={draft.name} /></a
              >
              <span class="label error">{message}</span>
              <a class="retry" href={installHref(draft)} onclick={() => (open = false)}
                >{t("instances.open")}</a
              >
            </div>
            <button
              type="button"
              class="icon-button"
              aria-label={t("account.dismiss")}
              {@attach tooltip(t("account.dismiss"))}
              onclick={() => (serverLibrary.failure = null)}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>
            </button>
          {/if}
        </div>
      {/if}
      {#each catalogs.active as [key, { queue, target, name }] (key)}
        {const instance = $derived(target.type === "instance" ? library.byId.get(target.id) : null)}
        {const busy = $derived(instance && activity(instance.id))}
        <div class="item reveal">
          <span class="thumb server count">{queue.size}</span>
          <div class="info">
            <a
              href={target.type === "instance"
                ? instanceHref(target.id)
                : installHref({ ...target, name })}
              onclick={() => (open = false)}
            >
              <DisplayName name={instance?.name ?? name} />
            </a>
            <span class="label project">{queue.title}</span>
            {#if queue.paused}
              <span class="label error">{t("catalog.paused")}</span>
              <button type="button" class="retry" onclick={() => queue.retry()}>
                {t("account.retry")}
              </button>
            {:else if busy}
              <GameTransfer {busy} />
            {:else}
              <span class="label"
                >{queue.writing ? t("instance.adding") : t("catalog.queued")}</span
              >
            {/if}
          </div>
          {#if queue.canCancel}
            {@render cancel(() => queue.cancelPending())}
          {/if}
        </div>
      {/each}
      {#each catalogs.waiting as [key, saved] (key)}
        <div class="item reveal">
          <span class="thumb server count">{saved.items.length}</span>
          <div class="info">
            <strong class="project">{saved.items[0]?.title}</strong>
            <span class="label error">{t("catalog.paused")}</span>
            <button type="button" class="retry" onclick={() => catalogs.resume(saved)}>
              {t("account.retry")}
            </button>
          </div>
          {@render cancel(() => catalogs.discard(saved))}
        </div>
      {/each}
      {#each transfers as { instance, busy } (instance.id)}
        {const launch = $derived(library.launches.get(instance.id))}
        <div class="item reveal">
          <span class="thumb" style:background={coverOf(instance.id, instance.cover)}></span>
          <div class="info">
            <a href={instanceHref(instance.id)} onclick={() => (open = false)}
              ><DisplayName name={instance.name} /></a
            >
            <GameTransfer {busy} />
          </div>
          {#if launch?.status === "preparing" && !library.tasks.has(instance.id)}
            <button
              type="button"
              class="icon-button"
              disabled={launch.cancelling}
              aria-label={t("downloads.cancel")}
              {@attach tooltip(t("downloads.cancel"))}
              onclick={() => cancelStart(instance.id)}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>
            </button>
          {/if}
        </div>
      {/each}
      {#each failures as { instance, error } (instance.id)}
        <div class="item reveal">
          <span class="thumb" style:background={coverOf(instance.id, instance.cover)}></span>
          <div class="info">
            <a href={instanceHref(instance.id)} onclick={() => (open = false)}
              ><DisplayName name={instance.name} /></a
            >
            <span class="label error">{describeError(error)}</span>
            <button
              type="button"
              class="retry"
              disabled={filesBusy(instance.id)}
              onclick={() => prepare(instance.id)}
            >
              {t("account.retry")}
            </button>
          </div>
          <button
            type="button"
            class="icon-button"
            aria-label={t("account.dismiss")}
            {@attach tooltip(t("account.dismiss"))}
            onclick={() => library.launches.delete(instance.id)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>
          </button>
        </div>
      {/each}
      {#if !active && !failed && !catalogs.active.size}
        <p class="empty reveal">{t("downloads.empty")}</p>
      {/if}
      <p class="note">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 3.5l7 3v5c0 4.5-3 7.8-7 9-4-1.2-7-4.5-7-9v-5zM8.8 12l2.2 2.2 4.2-4.4" />
        </svg>
        {t("downloads.note")}
      </p>
    </div>
  {/if}
</div>

{#snippet cancel(action: () => void)}
  <button
    type="button"
    class="icon-button"
    aria-label={t("catalog.cancelPending")}
    {@attach tooltip(t("catalog.cancelPending"))}
    onclick={action}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>
  </button>
{/snippet}

<style>
  .count {
    font-size: 15px;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .project {
    text-overflow: ellipsis;
    overflow: hidden;
    white-space: nowrap;
  }

  .downloads {
    position: relative;
    margin-right: 4px;
  }

  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .toggle {
    position: relative;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--text-2);
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease);
  }

  .toggle:hover,
  .toggle[aria-expanded="true"] {
    background: var(--surface-hover);
    color: var(--text);
  }

  .toggle.active {
    color: var(--gold);
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--gold) 55%, transparent));
  }

  .toggle.failed::after {
    content: "";
    position: absolute;
    top: 3px;
    right: 3px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--danger);
    box-shadow: 0 0 0 2px var(--surface-solid);
  }

  .outside {
    position: fixed;
    inset: 0;
    z-index: 30;
  }

  .pop {
    position: absolute;
    top: calc(100% + 8px);
    right: -60px;
    z-index: 31;
    display: grid;
    gap: 4px;
    width: 380px;
    max-height: calc(100dvh - var(--titlebar-height) - 16px);
    grid-auto-rows: max-content;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 16px 14px 14px;
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border),
      0 30px 60px -20px rgb(0 0 0 / 0.6);
    backdrop-filter: var(--glass);
  }

  h2 {
    margin: 0 0 6px 4px;
    font-size: 16px;
    font-weight: 800;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 4px;
  }

  .thumb {
    flex: none;
    width: 42px;
    height: 42px;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.18);
  }

  .server {
    display: grid;
    place-items: center;
    background: var(--field);
    color: var(--accent-fg);
  }

  .info {
    display: grid;
    flex: 1;
    gap: 3px;
    min-width: 0;
  }

  .info a:not(.retry) {
    overflow: hidden;
    color: var(--text);
    font-size: 14.5px;
    font-weight: 800;
    text-decoration: none;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .label {
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 650;
  }

  .label.error {
    color: var(--danger-text);
    overflow-wrap: anywhere;
  }

  .retry {
    text-decoration: none;
    justify-self: start;
    padding: 3px 0;
    background: none;
    border: none;
    font-size: 13px;
    font-weight: 800;
    color: var(--accent-fg);
  }

  .retry:hover:not(:disabled) {
    text-decoration: underline;
  }

  .icon-button svg {
    width: 16px;
    height: 16px;
    stroke-width: 2;
  }

  .empty {
    margin: 4px 4px 8px;
    color: var(--text-muted);
    font-size: 13.5px;
    font-weight: 650;
  }

  .note {
    display: flex;
    gap: 10px;
    margin: 6px 0 0;
    padding: 12px 4px 0;
    border-top: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.45;
  }

  .note svg {
    flex: none;
    width: 17px;
    height: 17px;
    color: var(--ok);
  }
</style>
