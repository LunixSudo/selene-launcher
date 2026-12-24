<script lang="ts">
  import { untrack } from "svelte";
  import { innerHeight, innerWidth } from "svelte/reactivity/window";
  import { relativeTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { imageReady } from "#lib/list-motion.ts";
  import { DeferredRows } from "#lib/state/deferred-rows.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { ScreenshotGalleryState, screenshotSrc } from "#lib/state/screenshots.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ListSurface from "./ListSurface.svelte";
  import ScreenshotViewer from "./ScreenshotViewer.svelte";

  let { instanceId }: { instanceId: string } = $props();

  const tiles = new DeferredRows('[role="tabpanel"]', ".gallery li", 460);
  const firstScreen = $derived(
    Math.ceil((innerWidth.current ?? 900) / 248) * Math.ceil((innerHeight.current ?? 580) / 205),
  );
  const gallery = $derived(new ScreenshotGalleryState(instanceId));
  const shots = $derived(gallery.shots ?? []);

  $effect(() => gallery.connect());
  $effect(() => {
    const current = gallery;
    const running = library.launches.get(instanceId)?.status === "running";
    untrack(() => current.setRunning(running));
  });
</script>

<ListSurface pending={!gallery.shots && !gallery.loadError}>
  {#snippet placeholder()}
    <div class="placeholders">
      {#each Array(firstScreen) as _, i (i)}
        <div class="pending"></div>
      {/each}
    </div>
  {/snippet}
  {#if gallery.loadError && !shots.length}
    <div class="toolbar reveal">
      <p class="notice error" role="alert">{gallery.loadError}</p>
      <button type="button" class="pill-button" onclick={() => gallery.load()}>
        {t("account.retry")}
      </button>
    </div>
  {:else if gallery.shots?.length === 0}
    <div class="empty-state">
      <h3>{t("screenshots.empty")}</h3>
      <p>{t("screenshots.emptyHint")}</p>
    </div>
  {:else}
    {#if (gallery.error || gallery.loadError) && !gallery.selected}
      <div class="toolbar reveal">
        <p class="notice error" role="alert">{gallery.error || gallery.loadError}</p>
        <button type="button" class="pill-button" onclick={() => gallery.load()}>
          {t("servers.reload")}
        </button>
      </div>
    {/if}
    <ul class="gallery reveal-rows" onfocusin={tiles.prepareNeighbours}>
      {#each shots as shot, index (shot.path)}
        {const deferred = $derived(
          index < firstScreen || index === shots.length - 1 ? null : tiles.defer(),
        )}
        {#if deferred && !deferred.ready}
          <li class="pending" aria-hidden="true" {@attach deferred.observe}></li>
        {:else}
          {const copied = $derived(gallery.copied === shot.name)}
          {const failed = $derived(gallery.unreadable.has(shot))}
          <li class={["tile", { reveal: deferred !== null }]}>
            <button
              type="button"
              class="preview"
              aria-label={`${t("screenshots.preview")} · ${shot.name}`}
              {@attach tooltip(t("screenshots.preview"))}
              disabled={gallery.working}
              aria-haspopup="dialog"
              onclick={() => gallery.show(shot)}
            >
              {#if failed}
                <span class="failed">{t("screenshots.failed")}</span>
              {:else}
                <img
                  class="fade-image"
                  src={screenshotSrc(shot)}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onload={imageReady}
                  onerror={() => gallery.unreadable.add(shot)}
                >
              {/if}
            </button>
            <div class="bar">
              <div class="caption">
                <strong {@attach overflowTooltip(shot.name)}>{shot.name}</strong>
                {#if copied}
                  <span class="copied" role="status">{t("screenshots.copied")}</span>
                {:else if shot.takenAt}
                  <time datetime={shot.takenAt}>{relativeTime(shot.takenAt)}</time>
                {/if}
              </div>
              <button
                type="button"
                class="icon-button"
                {@attach tooltip(copied ? t("screenshots.copied") : t("screenshots.copy"))}
                aria-label={t("screenshots.copy")}
                disabled={gallery.working || failed}
                onclick={() => gallery.run("copy", shot)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.copy} /></svg>
              </button>
              <button
                type="button"
                class="icon-button danger"
                {@attach tooltip(t("screenshots.delete"))}
                aria-label={t("screenshots.delete")}
                disabled={gallery.working}
                aria-haspopup="dialog"
                onclick={() => gallery.askDelete(shot)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.delete} /></svg>
              </button>
            </div>
          </li>
        {/if}
      {/each}
    </ul>
    {#if gallery.selected}
      <ScreenshotViewer {gallery} shot={gallery.selected} count={shots.length} />
    {/if}
    {#if gallery.deleting}
      <ConfirmDialog
        bind:open={gallery.confirming}
        title={t("screenshots.delete")}
        message={t("screenshots.moveToTrash", { name: gallery.deleting.name })}
        confirmLabel={t("screenshots.delete")}
        onconfirm={() => gallery.remove()}
      />
    {/if}
  {/if}
</ListSurface>

<style>
  .gallery,
  .placeholders {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 248px), 1fr));
    gap: 16px;
  }

  .gallery {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tile,
  .pending {
    min-width: 0;
    border-radius: var(--radius-md);
    background: var(--surface-strong);
  }

  .preview {
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    border-radius: var(--radius-md) var(--radius-md) 0 0;
    background: var(--field);
    cursor: zoom-in;
  }

  .preview:focus-visible {
    outline-offset: -4px;
  }

  img,
  .failed,
  .pending::before {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }

  img {
    border-radius: inherit;
  }

  .failed {
    display: grid;
    place-items: center;
    color: var(--text-2);
    font-size: 13px;
    padding: 18px;
  }

  .pending::before {
    content: "";
    margin-bottom: 58px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 58px;
    padding: 8px 6px 8px 12px;
  }

  .caption {
    display: grid;
    gap: 2px;
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
  }

  strong {
    overflow: hidden;
    color: var(--text);
    font-size: 13px;
    font-weight: 750;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .copied {
    color: var(--ok);
  }
</style>
