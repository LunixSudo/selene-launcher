<script lang="ts">
  import MoonPhase from "#lib/components/MoonPhase.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { createSkinPreview, type SkinView } from "#lib/state/skin-viewer.svelte.ts";

  let props: SkinView = $props();
  const preview = createSkinPreview(() => props);
</script>

<div class="viewer-slot">
  <div class="viewer" class:shown={preview.shown}>
    {#key preview.session}
      <canvas
        {@attach preview.mount}
        onpointerdown={preview.press}
        onpointerup={preview.release}
        onpointercancel={preview.cancel}
      ></canvas>
    {/key}
  </div>
  {#if preview.error}
    <div class="texture-error">
      <span role="status">{t(preview.error)}</span>
      <button type="button" class="pill-button" onclick={preview.retry}>
        {t("account.retry")}
      </button>
    </div>
  {:else if !preview.shown}
    <div class="loading" role="status">
      <MoonPhase percent={50} />
      {t("skins.loadingPreview")}
    </div>
  {/if}
</div>
{#if preview.capeFailed && preview.shown}
  <div class="cape-error">
    <span role="status">{t("skins.capeError")}</span>
    <button type="button" class="pill-button" onclick={preview.retry}>{t("account.retry")}</button>
  </div>
{:else}
  <p class="hint" class:hidden={!preview.shown}>{t("skins.dragHint")}</p>
{/if}

<style>
  .viewer-slot {
    display: grid;
    place-items: center;
    width: 100%;
    min-height: 0;
  }

  .viewer,
  .texture-error,
  .loading {
    grid-area: 1 / 1;
  }

  .texture-error,
  .cape-error,
  .loading {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    font-size: 13px;
    text-align: center;
  }

  .texture-error {
    z-index: 1;
    flex-direction: column;
  }

  .loading {
    pointer-events: none;
    color: var(--text-muted);
  }

  .viewer {
    position: relative;
    width: min(260px, 100%);
    height: 100%;
    max-height: 360px;
    opacity: 0;
    pointer-events: none;
    transition: opacity 100ms ease-out;
  }

  .viewer.shown {
    opacity: 1;
    pointer-events: auto;
  }

  canvas {
    position: absolute;
    inset: 0;
    cursor: grab;
    touch-action: none;
  }

  .hint {
    margin: -6px 0 0;
    color: var(--text-muted);
    font-size: 12px;
    text-align: center;
  }

  .hint.hidden {
    visibility: hidden;
  }

  canvas:active {
    cursor: grabbing;
  }
</style>
