<script lang="ts">
  import { tick } from "svelte";
  import type { Screenshot } from "#lib/api.ts";
  import { openModal } from "#lib/dialog.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { imageReady } from "#lib/list-motion.ts";
  import { type ScreenshotGalleryState, screenshotSrc } from "#lib/state/screenshots.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";

  let {
    gallery,
    shot,
    count,
  }: {
    gallery: ScreenshotGalleryState;
    shot: Screenshot;
    count: number;
  } = $props();

  let viewport = $state<HTMLDivElement>();
  let zoomed = $state(false);
  const failed = $derived(gallery.unreadable.has(shot));
  const copied = $derived(gallery.copied === shot.name);
  const zoomLabel = $derived(zoomed ? t("screenshots.fit") : t("screenshots.actualSize"));

  async function select(index: number) {
    if (gallery.working || index < 0 || index >= count || index === gallery.index) return;
    zoomed = false;
    gallery.select(index);
    await tick();
    const dialog = viewport?.closest("dialog");
    if (dialog?.open && document.activeElement === document.body) dialog.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || !viewport?.closest("dialog[open]")) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    switch (event.key) {
      case "ArrowLeft":
        select(gallery.index - 1);
        break;
      case "ArrowRight":
        select(gallery.index + 1);
        break;
      case "Home":
        select(0);
        break;
      case "End":
        select(count - 1);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  async function zoom(event: MouseEvent) {
    const frame = viewport;
    if (!frame) return;
    const target = event.target;
    const image =
      target instanceof HTMLImageElement && event.detail ? target.getBoundingClientRect() : null;
    const x = image ? (event.clientX - image.left) / image.width : 0.5;
    const y = image ? (event.clientY - image.top) / image.height : 0.5;
    zoomed = !zoomed;
    if (!zoomed) return;
    await tick();
    frame.scrollTo(
      frame.scrollWidth * x - frame.clientWidth / 2,
      frame.scrollHeight * y - frame.clientHeight / 2,
    );
  }
</script>

<svelte:window {onkeydown} />

<dialog aria-label={shot.name} {@attach openModal} onclose={() => (gallery.index = -1)}>
  <header>
    <div class="caption" aria-live="polite" aria-atomic="true">
      <span>{gallery.index + 1} / {count}</span>
      <strong {@attach overflowTooltip(shot.name)}>{shot.name}</strong>
    </div>
    <button
      type="button"
      class="icon-button"
      disabled={failed}
      aria-label={zoomLabel}
      {@attach tooltip(zoomLabel)}
      onclick={zoom}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d={UI_ICONS.search} />
        <path d={zoomed ? "M8 11h6" : "M8 11h6M11 8v6"} />
      </svg>
    </button>
    <button
      type="button"
      class="icon-button external"
      disabled={gallery.working}
      aria-label={t("screenshots.openInApp")}
      {@attach tooltip(t("screenshots.openInApp"))}
      onclick={() => gallery.run("open", shot)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M14 4h6v6M20 4l-9 9M9 5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-3" />
      </svg>
    </button>
    <button
      type="button"
      class="icon-button copy"
      disabled={gallery.working || failed}
      aria-label={t("screenshots.copy")}
      {@attach tooltip(t("screenshots.copy"))}
      onclick={() => gallery.run("copy", shot)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d={copied ? "M4 13l5 5 11-12" : UI_ICONS.copy} />
      </svg>
    </button>
    <form method="dialog">
      <button
        type="submit"
        class="icon-button"
        aria-label={t("window.close")}
        {@attach tooltip(t("window.close"))}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M6 18 18 6" /></svg>
      </button>
    </form>
  </header>
  {#if gallery.error}
    <p role="alert">{gallery.error}</p>
  {:else if copied}
    <p role="status">{t("screenshots.copied")}</p>
  {/if}
  <div class="stage">
    <button
      type="button"
      class="icon-button"
      disabled={gallery.working || gallery.index === 0}
      aria-label={t("screenshots.previous")}
      aria-keyshortcuts="ArrowLeft"
      {@attach tooltip(t("screenshots.previous"))}
      onclick={() => select(gallery.index - 1)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
    <div class="viewport" bind:this={viewport}>
      {#key shot.path}
        {#if failed}
          <div class="failed" role="alert">{t("screenshots.failed")}</div>
        {:else}
          <button
            type="button"
            class={["picture", { zoomed }]}
            aria-label={zoomLabel}
            onclick={zoom}
          >
            <img
              class="fade-image"
              src={screenshotSrc(shot)}
              onload={imageReady}
              alt={shot.name}
              draggable="false"
              onerror={() => gallery.unreadable.add(shot)}
            >
          </button>
        {/if}
      {/key}
    </div>
    <button
      type="button"
      class="icon-button"
      disabled={gallery.working || gallery.index + 1 === count}
      aria-label={t("screenshots.next")}
      aria-keyshortcuts="ArrowRight"
      {@attach tooltip(t("screenshots.next"))}
      onclick={() => select(gallery.index + 1)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg>
    </button>
  </div>
</dialog>

<style>
  dialog {
    width: calc(100vw - 32px);
    height: calc(100dvh - 32px);
    max-width: none;
    max-height: none;
    border-radius: var(--radius-lg);
    color: var(--text);
    background: var(--surface-solid);
    padding: 0;
    border: 1px solid var(--border);
    overflow: hidden;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header,
  .caption,
  .stage {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  header {
    padding: 10px 12px 10px 18px;
  }

  .caption {
    flex: 1;
    gap: 16px;
    min-width: 0;
    font-size: 14px;
  }

  span {
    flex: none;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  strong {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  p {
    position: absolute;
    z-index: 1;
    bottom: 26px;
    inset-inline: 56px;
    width: fit-content;
    max-width: calc(100% - 112px);
    margin: auto;
    padding: 8px 14px;
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    box-shadow: 0 2px 10px rgb(0 0 0 / 0.18);
    font-size: 13px;
    color: var(--ok);
    pointer-events: none;
  }

  p[role="alert"] {
    color: var(--danger-text);
  }

  .stage {
    flex: 1;
    min-height: 0;
    padding: 0 6px 12px;
  }

  .icon-button:disabled {
    opacity: 0.38;
  }

  .stage .icon-button {
    height: 48px;
  }

  .viewport {
    height: 100%;
    flex: 1;
    overflow: auto;
    overscroll-behavior: contain;
    border-radius: var(--radius-sm);
    background: var(--field);
  }

  .picture,
  .failed {
    display: flex;
    width: 100%;
    height: 100%;
    justify-content: center;
    align-items: center;
  }

  .picture {
    cursor: zoom-in;
    border: none;
    padding: 0;
    background: none;
  }

  .picture:focus-visible {
    outline-offset: -3px;
  }

  .picture.zoomed {
    width: max-content;
    height: max-content;
    min-width: 100%;
    min-height: 100%;
    cursor: zoom-out;
  }

  img {
    display: block;
    flex: none;
    max-width: 100%;
    max-height: 100%;
  }

  .zoomed img {
    max-width: none;
    max-height: none;
  }
</style>
