<script lang="ts">
  import type { Instance } from "#lib/api.ts";
  import { coverOf, iconOf } from "#lib/appearance.ts";
  import { closedJustNowBy } from "#lib/components/ContextMenu.svelte";
  import LaunchButton from "#lib/components/LaunchButton.svelte";
  import LaunchTarget from "#lib/components/LaunchTarget.svelte";
  import { playTime, relativeTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { type LaunchState, library } from "#lib/state/instances.svelte.ts";

  let {
    instance,
    launch,
    onmenu,
    variant = "card",
  }: {
    instance: Instance;
    launch: LaunchState | undefined;
    onmenu: (x: number, y: number) => void;
    /** A tile in the grid, the wide tile of the last played one, or a line in the list. */
    variant?: "card" | "wide" | "row";
  } = $props();

  const running = $derived(launch?.status === "running");
  const href = $derived(`/instance/${instance.id}`);
  let worldTarget = $state("");
  const loaderName = $derived(
    instance.loader ? LOADER_NAMES[instance.loader.loader] : t("instances.vanilla"),
  );
  const error = $derived(
    instance.pack?.installing && !library.tasks[instance.id] && !library.updatingPacks[instance.id]
      ? t("errors.packIncomplete")
      : launch?.status === "failed"
        ? t(`errors.${launch.error.kind}`)
        : library.crashes[instance.id]
          ? t("crash.title")
          : null,
  );

  function lastPlayed(): string {
    return instance.lastPlayed
      ? t("instances.lastPlayed", { time: relativeTime(instance.lastPlayed) })
      : t("instances.neverPlayed");
  }

  function summary(): string {
    return instance.playSeconds >= 60
      ? `${lastPlayed()} · ${t("instances.playTime", { time: playTime(instance.playSeconds) })}`
      : lastPlayed();
  }

  function openMenu(event: MouseEvent) {
    event.preventDefault();
    onmenu(event.clientX, event.clientY);
  }

  function openMenuFromButton(event: MouseEvent) {
    const trigger = event.currentTarget as HTMLButtonElement;
    if (closedJustNowBy(trigger)) return;
    const rect = trigger.getBoundingClientRect();
    onmenu(rect.left, rect.bottom + 6);
  }
</script>

{#snippet moreButton()}
  <button
    type="button"
    class="more"
    aria-haspopup="menu"
    aria-label={t("instances.actions")}
    onclick={openMenuFromButton}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.more} /></svg>
  </button>
{/snippet}

{#snippet meta()}
  <span class="chip">{loaderName}</span>
  <span class="version">{instance.version}</span>
{/snippet}

{#snippet title()}
  <h2><a {href} title={instance.name}>{instance.name}</a></h2>
{/snippet}

<article class="card {variant}" oncontextmenu={openMenu}>
  {#if variant === "row"}
    <span class="mini" style:background={coverOf(instance.id, instance.cover)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d={iconOf(instance.icon)} /></svg>
    </span>
    <div class="info">
      {@render title()}
      <p class="meta">
        {@render meta()}
        {#if error}
          <span class="error" role="alert">{error}</span>
        {/if}
      </p>
    </div>
    <p class="summary">{summary()}</p>
    <LaunchButton {instance} {launch} {variant} />
    {@render moreButton()}
  {:else if variant === "wide"}
    <div class="cover" style:background={coverOf(instance.id, instance.cover)}></div>
    {@render moreButton()}
    <div class="body">
      <span class="tile">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={iconOf(instance.icon)} /></svg>
      </span>
      <div class="titles">
        <p class="summary">{summary()}</p>
        {@render title()}
      </div>
    </div>
    <p class="meta">
      {@render meta()}
      {#if error}
        <span class="error" role="alert">{error}</span>
      {/if}
    </p>
    <div class="actions">
      <LaunchButton {instance} {launch} {variant} world={worldTarget} />
      <LaunchTarget {instance} {running} bind:value={worldTarget}>
        {#snippet fallback()}
          <a class="open" {href}>{t("instances.open")}</a>
        {/snippet}
      </LaunchTarget>
    </div>
  {:else}
    <div class="cover" style:background={coverOf(instance.id, instance.cover)}>
      <span class="tile">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={iconOf(instance.icon)} /></svg>
      </span>
    </div>
    {@render moreButton()}
    <div class="body">
      {@render title()}
      <p class="meta">
        {@render meta()}
        <span class="when">
          {instance.lastPlayed ? relativeTime(instance.lastPlayed) : t("instances.fresh")}
        </span>
      </p>
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
    </div>
    <LaunchButton {instance} {launch} {variant} />
  {/if}
</article>

<style>
  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .tile svg {
    width: 20px;
    height: 20px;
    stroke: #ffffff;
  }

  .mini svg {
    width: 20px;
    height: 20px;
    stroke: #ffffff;
  }

  .more svg {
    stroke-width: 3;
  }

  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    isolation: isolate;
    border-radius: var(--radius-lg);
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border);
    backdrop-filter: var(--glass);
    transition: translate 310ms var(--spring);
  }

  .card:is(:hover, :focus-within) {
    outline: 1px solid color-mix(in srgb, var(--text) 20%, transparent);
  }

  .card:has(h2 a:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .cover {
    position: relative;
    flex: none;
    height: 100px;
    image-rendering: pixelated;
  }

  .tile {
    position: absolute;
    bottom: 10px;
    left: 12px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    background: rgb(16 14 38 / 0.62);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.25);
    pointer-events: none;
  }

  .more {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: rgb(14 12 32 / 0.65);
    color: #ffffff;
    opacity: 0;
    transition: opacity 150ms var(--ease);
  }

  .card:where(:hover, :focus-within) .more {
    opacity: 1;
  }

  @media (hover: none) {
    .more {
      opacity: 1;
    }
  }

  .more:hover {
    background: rgb(14 12 32 / 0.9);
  }

  .body {
    flex: 1;
    min-width: 0;
    padding: 12px 15px 0;
  }

  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 17px;
    font-weight: 800;
    letter-spacing: -0.015em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h2 a {
    color: inherit;
    text-decoration: none;
  }

  h2 a:focus-visible {
    outline: none;
  }

  h2 a::after {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    content: "";
  }

  p {
    margin: 0;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin-top: 7px;
    font-size: 13px;
  }

  .body .meta {
    flex-wrap: wrap;
    row-gap: 4px;
  }

  .chip {
    flex: none;
    padding: 3px 8px;
    border-radius: 7px;
    background: var(--field);
    color: var(--text-2);
    font-size: 11.5px;
    font-weight: 800;
  }

  .version {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 750;
  }

  .when {
    margin-left: auto;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 650;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    margin-top: 6px;
    overflow: hidden;
    color: var(--danger-text);
    font-size: 12.5px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The last played instance takes two columns and shows its cover across the whole tile. */
  @container collection (min-width: 496px) {
    .card.wide {
      grid-column: span 2;
    }
  }

  .wide {
    justify-content: flex-end;
    min-height: 242px;
    color: #ffffff;
  }

  .wide .cover {
    position: absolute;
    inset: 0;
    z-index: -1;
    height: auto;
  }

  .wide .cover::after {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(to top, rgb(9 7 24 / 0.94), rgb(12 9 32 / 0.54) 52%, transparent 90%),
      linear-gradient(65deg, rgb(13 9 33 / 0.48), transparent 80%);
    content: "";
  }

  .wide .body {
    display: flex;
    flex: none;
    align-items: center;
    gap: 14px;
    padding: 18px 20px 0;
  }

  .wide .tile {
    position: static;
    flex: none;
    width: 46px;
    height: 46px;
    border-radius: var(--radius-md);
    background: rgb(255 255 255 / 0.12);
  }

  .wide .tile svg {
    width: 26px;
    height: 26px;
  }

  .titles {
    min-width: 0;
  }

  .wide .summary {
    overflow: hidden;
    color: rgb(255 255 255 / 0.78);
    font-size: 13px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wide h2 {
    font-family: var(--font-display);
    font-size: clamp(23px, 2.5cqi, 28px);
    font-weight: var(--display-weight);
    line-height: 1.1;
  }

  .wide .meta {
    padding: 0 20px;
  }

  .wide .chip {
    background: color-mix(in srgb, var(--accent) 60%, rgb(0 0 0 / 0.3));
    color: #ffffff;
  }

  .wide .error {
    margin: 0;
    color: #ff9a9e;
  }

  .actions {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    padding: 14px 20px 18px;
    --target-width: clamp(180px, 51%, 260px);
    --target-fill: rgb(255 255 255 / 0.14);
    --target-edge: rgb(255 255 255 / 0.22);
    --target-hover: rgb(255 255 255 / 0.22);
  }

  .open {
    display: grid;
    flex: none;
    place-items: center;
    padding: 0 16px;
    height: 42px;
    border: none;
    border-radius: 999px;
    background: var(--target-fill);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.22);
    color: #ffffff;
    font-weight: 750;
    text-decoration: none;
    backdrop-filter: var(--overlay-blur, blur(12px));
    transition:
      background 150ms var(--ease),
      transform 260ms var(--spring);
  }

  .open:hover {
    background: rgb(255 255 255 / 0.22);
  }

  .open:active {
    transform: scale(0.96);
  }

  .row {
    flex-direction: row;
    align-items: center;
    gap: 14px;
    height: 66px;
    padding: 0 10px 0 12px;
    border-radius: var(--radius-md);
  }

  .mini {
    display: grid;
    flex: none;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.2);
  }

  .info {
    flex: 1;
    min-width: 0;
  }

  .row h2 {
    font-size: 15.5px;
  }

  .row .meta {
    margin-top: 4px;
  }

  .row .error {
    margin: 0;
  }

  .row .summary {
    flex: 0 1 240px;
    min-width: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 650;
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @container collection (width < 700px) {
    .row .summary {
      display: none;
    }
  }

  .card.row .more {
    position: relative;
    top: auto;
    right: auto;
    background: transparent;
    color: var(--text-muted);
    opacity: 1;
    backdrop-filter: none;
  }

  .card.row .more:hover {
    background: var(--field);
    color: var(--text);
  }

  :global(:where([data-motion="on"])) .card:where(:not(.row)):hover {
    translate: 0 -2px;
  }
</style>
