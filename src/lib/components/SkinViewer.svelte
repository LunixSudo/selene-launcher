<script lang="ts">
  import MoonPhase from "#lib/components/MoonPhase.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { createSkinPreview, type SkinView } from "#lib/state/skin-viewer.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  let props: SkinView = $props();
  const preview = createSkinPreview(() => props);
  const turns = [
    { direction: -1, key: "ArrowLeft", label: "skins.turnLeft" },
    { direction: 1, key: "ArrowRight", label: "skins.turnRight" },
  ] as const;

  function rotate(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const turn = turns.find((option) => option.key === event.key);
    if (!turn) return;
    event.preventDefault();
    if (!event.repeat) preview.turn(turn.direction);
  }
</script>

<div class="viewer-slot">
  <div class={["viewer", { shown: preview.shown }]}>
    {#key preview.session}
      <canvas
        {@attach preview.mount}
        onpointerdown={preview.press}
        onpointerup={preview.release}
        onpointercancel={preview.cancel}
      ></canvas>
    {/key}
  </div>
  {#if preview.shown}
    {#each turns as turn (turn.key)}
      <button
        type="button"
        class={["icon-button", "turn", "reveal", { right: turn.direction > 0 }]}
        aria-label={t(turn.label)}
        aria-keyshortcuts={turn.key}
        {@attach tooltip(t(turn.label))}
        onkeydown={rotate}
        onclick={() => preview.turn(turn.direction)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M3 4v7h7M3.3 11A9 9 0 1 1 5 17" />
        </svg>
      </button>
    {/each}
  {:else if preview.error}
    <div class="texture-error reveal">
      <span role="status">{t(preview.error)}</span>
      <button type="button" class="pill-button" onclick={preview.retry}>
        {t("account.retry")}
      </button>
    </div>
  {:else}
    <div class="loading" role="status">
      <MoonPhase percent={50} />
      {t("skins.loadingPreview")}
    </div>
  {/if}
</div>
{#if preview.capeFailed && preview.shown}
  <div class="cape-error reveal">
    <span role="status">{t("skins.capeError")}</span>
    <button type="button" class="pill-button" onclick={preview.retry}>{t("account.retry")}</button>
  </div>
{:else}
  <p class={["hint", { hidden: !preview.shown }]}>{t("skins.dragHint")}</p>
{/if}

<style>
  .viewer-slot {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    min-height: 0;
  }

  .turn {
    position: absolute;
    bottom: 0;
    left: 0;
    background: var(--field);
    color: var(--text-2);
  }

  .turn.right {
    right: 0;
    left: auto;
  }

  .right svg {
    scale: -1 1;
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
    width: 100%;
    height: 100%;
    max-height: 360px;
    overflow: clip;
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
