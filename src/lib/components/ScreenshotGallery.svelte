<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { relativeTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { ScreenshotGalleryState } from "#lib/state/screenshots.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  let { instanceId }: { instanceId: string } = $props();

  const gallery = $derived(new ScreenshotGalleryState(instanceId));
  const status = $derived(library.launches[instanceId]?.status);

  $effect(() => {
    void status;
    return gallery.connect();
  });
</script>

{#if gallery.loadError}
  <div class="toolbar">
    <p class="notice error" role="alert">{gallery.loadError}</p>
    <button type="button" class="pill-button" onclick={() => gallery.load()}>
      {t("account.retry")}
    </button>
  </div>
{:else if !gallery.shots}
  <p class="notice" role="status">{t("instance.loadingMore")}</p>
{:else if gallery.shots.length === 0}
  <div class="empty-state">
    <h3>{t("screenshots.empty")}</h3>
    <p>{t("screenshots.emptyHint")}</p>
  </div>
{:else}
  {#if gallery.error}
    <p class="notice error" role="alert">{gallery.error}</p>
  {/if}
  <ul class="gallery">
    {#each gallery.shots as shot (shot.path)}
      {@const copied = gallery.copied === shot.name}
      <li>
        <button
          type="button"
          class="preview"
          aria-label={`${t("screenshots.open")} · ${shot.name}`}
          {@attach tooltip(t("screenshots.open"))}
          disabled={gallery.working}
          onclick={() => gallery.run("open", shot)}
        >
          <img src={convertFileSrc(shot.path)} alt="" loading="lazy" decoding="async">
        </button>
        <div class="bar">
          <div class="caption">
            <strong {@attach tooltip(shot.name)}>{shot.name}</strong>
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
            disabled={gallery.working}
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
            onclick={() => gallery.run("delete", shot)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.delete} /></svg>
          </button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 248px), 1fr));
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    min-width: 0;
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--surface-strong);
  }

  .preview {
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    background: var(--field);
    cursor: zoom-in;
  }

  .preview:focus-visible {
    outline-offset: -4px;
  }

  img {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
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
