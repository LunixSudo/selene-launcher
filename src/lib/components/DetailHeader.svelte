<script lang="ts">
  import type { Snippet } from "svelte";
  import { coverOf, iconOf, sceneOf } from "#lib/appearance.ts";
  import { goBack } from "#lib/history.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import DisplayName from "./DisplayName.svelte";

  let {
    href,
    back,
    itemId,
    name,
    cover = null,
    icon = null,
    engine,
    version,
    facts,
    children,
  }: {
    href: string;
    back: string;
    itemId: string;
    name: string;
    cover?: string | null;
    icon?: string | null;
    engine: string;
    version: string;
    facts?: Snippet;
    children: Snippet;
  } = $props();
</script>

<header>
  <a
    class="back-link"
    {href}
    onclick={(event) => {
      if (!event.ctrlKey && !event.shiftKey && !event.metaKey && goBack(href))
        event.preventDefault();
    }}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3L5 8l5 5" /></svg>
    {back}
  </a>
  <div class="heading">
    <div class="panorama" style:background={coverOf(itemId, cover)} aria-hidden="true">
      {#if !sceneOf(itemId, cover)}
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={iconOf(icon)} /></svg>
      {/if}
    </div>
    <h1 class="page-title" {@attach overflowTooltip(name)}><DisplayName {name} /></h1>
    <div class="facts">
      <span class="fact"><span class="chip">{engine}</span>{version}</span>
      {#if facts}
        <span class="fact">{@render facts()}</span>
      {/if}
    </div>
  </div>
  <div class="actions">
    {@render children()}
  </div>
</header>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 20px;
    padding-top: 4px;
  }

  .back-link {
    flex-basis: 100%;
  }

  .heading {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    column-gap: 16px;
    flex: 1 1 220px;
    min-width: 0;
  }

  .panorama {
    display: grid;
    grid-row: span 2;
    place-items: center;
    align-self: center;
    width: clamp(128px, 16cqi, 192px);
    aspect-ratio: 8 / 3;
    border-radius: var(--radius-md);
    box-shadow: inset 0 0 0 1px var(--edge-top);
    image-rendering: pixelated;
  }

  .panorama svg {
    width: 28px;
    height: 28px;
    stroke: white;
  }

  h1 {
    overflow: hidden;
    font-size: clamp(29px, 3.25cqi, 38px);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .facts {
    --spacing: 8px;
    display: flex;
    flex-wrap: wrap;
    gap: 2px calc(var(--spacing) * 2 + 3px);
    overflow: hidden;
    margin-top: 9px;
  }

  @media (max-height: 660px) {
    .facts {
      margin-top: 5px;
    }
  }

  .fact {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 26px;
    color: var(--text-2);
    font-size: 13.5px;
    font-weight: 750;
    overflow-wrap: anywhere;
  }

  .fact:empty {
    display: none;
  }

  /* Clip the separator when the second fact moves to a line of its own. */
  .fact + .fact::before {
    position: absolute;
    right: calc(100% + var(--spacing));
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-muted);
    content: "";
  }

  .chip {
    padding: 3px 10px;
    border-radius: 7px;
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-size: 11.5px;
    font-weight: 800;
    white-space: nowrap;
  }

  .actions {
    --action-gap: 10px;
    --round-size: 40px;
    --play-width: 172px;
    --target-height: 46px;
    --target-width: 200px;
    --target-fill: var(--panel-bg);
    --progress-width: calc(var(--play-width) + var(--action-gap) + var(--target-width));
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--action-gap);
    min-width: 0;
    max-width: 100%;
    margin-left: auto;
    white-space: nowrap;
  }

  .actions:has(:global(.world-target)) {
    min-width: min(100%, var(--progress-width) + 3 * (var(--round-size) + var(--action-gap)));
  }

  .actions:has(:global(.world-target)) :global(.play:disabled) {
    width: var(--progress-width);
  }

  .actions :global(.play:disabled + .world-target) {
    display: none;
  }

  .actions :global(.round svg) {
    width: 19px;
    height: 19px;
    stroke: currentColor;
  }

  .panorama svg,
  .actions :global(.round svg) {
    fill: none;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .actions :global(.round) {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--round-size);
    height: var(--round-size);
    padding: 0;
    border: none;
    border-radius: 50%;
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text-2);
    backdrop-filter: var(--glass);
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease),
      transform 260ms var(--spring);
  }

  .actions :global(.round:hover:enabled) {
    background: var(--surface-hover);
    color: var(--text);
  }

  .actions :global(.round:active:enabled) {
    transform: scale(0.94);
  }

  .actions :global(.round.checking svg) {
    animation: spin 0.9s linear infinite var(--loop-state);
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @container (840px <= width < 980px) {
    header {
      column-gap: 14px;
    }

    .heading {
      column-gap: 12px;
    }

    .panorama {
      width: 96px;
      border-radius: var(--radius-sm);
    }

    h1 {
      font-size: 25px;
    }

    .facts {
      --spacing: 6px;
    }

    .fact {
      gap: 6px;
      min-height: 22px;
      font-size: 12.5px;
    }

    .actions {
      --action-gap: 8px;
      --round-size: 36px;
      --target-width: 184px;
      --play-width: 132px;
    }
  }

  @container (width < 840px) {
    .actions {
      justify-content: flex-start;
      --action-gap: 8px;
      margin: 4px auto 0 0;
      --target-width: 188px;
    }

    .heading {
      flex-basis: 100%;
    }
  }
</style>
