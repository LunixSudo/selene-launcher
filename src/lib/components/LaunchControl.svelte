<script lang="ts">
  import { UI_ICONS } from "#lib/icons.ts";
  import type { LaunchActivity } from "#lib/state/instances.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import MoonPhase from "./MoonPhase.svelte";

  let {
    label,
    variant,
    describedBy,
    running,
    disabled,
    onclick,
    hint,
    retry = false,
    busy = null,
  }: {
    label: string;
    variant: "card" | "wide" | "row" | "detail";
    describedBy?: string;
    running: boolean;
    disabled: boolean;
    onclick: () => void;
    hint?: string;
    retry?: boolean;
    busy?: LaunchActivity | null;
  } = $props();

  const progress = $derived(busy?.background ? null : busy);
  const component = $derived(variant === "detail" ? undefined : progress?.component);
  const caption = $derived(component ?? label);
  const detail = $derived(hint ?? (progress?.label === caption ? undefined : progress?.label));
</script>

<button
  type="button"
  class={[
    "play",
    { running, loading: !!progress, retry: retry && !busy, waiting: progress?.percent === 0 },
  ]}
  data-variant={variant}
  aria-describedby={describedBy}
  aria-label={hint ?? busy?.label}
  title={detail}
  aria-busy={!!busy}
  {disabled}
  {onclick}
>
  {#if progress}
    <span
      class="progress reveal"
      aria-hidden="true"
      style:transform={`translateX(${progress.percent - 100}%)`}
    ></span>
  {/if}
  {#if progress}
    <MoonPhase percent={progress.percent} />
  {:else if busy?.background}
    <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="9" fill="none" />
      <path d="M10 8.5v7l5.5-3.5Z" stroke="none" />
    </svg>
  {:else if retry}
    <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M20 6v5h-5M20 11a8 8 0 1 0-2 6" fill="none" />
    </svg>
  {:else}
    <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
      <path d={running ? UI_ICONS.stop : UI_ICONS.play} />
    </svg>
  {/if}
  <span class="label" {@attach busy && !detail ? overflowTooltip(caption) : undefined}>
    {caption}
  </span>
  {#if progress && component && (progress.count || progress.percent > 0)}
    <span class="percent">{progress.count ?? `${progress.percent}%`}</span>
  {/if}
</button>

<style>
  .play {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 40px;
    padding: 0 18px;
    overflow: hidden;
    border: none;
    border-radius: 12px;
    background: var(--accent);
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.22),
      0 8px 20px -10px color-mix(in srgb, var(--accent) 75%, transparent);
    color: var(--accent-text);
    font-size: 14.5px;
    font-weight: 800;
    transition:
      color 140ms var(--ease),
      background-color 140ms var(--ease),
      transform 260ms var(--spring);
  }

  .play > :global(*) {
    position: relative;
  }

  .play > .progress {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: rgb(255 255 255 / 0.2);
    pointer-events: none;
    transition: transform 200ms var(--ease);
  }

  .play.waiting::before {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: linear-gradient(90deg, transparent, rgb(255 255 255 / 0.19), transparent);
  }

  :global([data-motion="on"]) .play.waiting::before {
    animation: sweep 1.65s ease-in-out infinite var(--loop-state);
  }

  @keyframes sweep {
    from {
      translate: -100% 0;
    }
    to {
      translate: 100% 0;
    }
  }

  :global([data-motion="on"]) .play:not(.waiting) .progress::before {
    position: absolute;
    inset: 0 0 0 -28px;
    background:
      linear-gradient(
        -45deg,
        transparent 25%,
        rgb(255 255 255 / 0.14) 25% 50%,
        transparent 50% 75%,
        rgb(255 255 255 / 0.14) 75%
      )
      0 0 / 28px 28px;
    animation: stripes 900ms linear infinite var(--loop-state);
    content: "";
  }

  @keyframes stripes {
    to {
      transform: translateX(28px);
    }
  }

  .glyph {
    width: 14px;
    height: 14px;
    color: var(--play-icon, currentColor);
    fill: currentColor;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .play:not([data-variant="detail"]) {
    z-index: 1;
    flex: none;
  }

  .play[data-variant="card"] {
    height: 37px;
    margin: 14px;
  }

  @media (height <= 680px) {
    .play[data-variant="card"] {
      margin-top: 10px;
    }
  }

  .play:where([data-variant="card"], [data-variant="row"]):not(
    .running,
    .loading,
    :hover,
    :focus-visible
  ) {
    background: color-mix(in srgb, var(--accent-soft) 64%, var(--field));
    box-shadow: inset 0 0 0 1px var(--accent-soft);
    color: var(--text);
    --play-icon: var(--accent-fg);
  }

  .play .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .percent {
    flex: none;
    font-variant-numeric: tabular-nums;
    font-weight: 750;
  }

  .play:disabled {
    cursor: default;
  }

  .play.running {
    background: var(--surface-hover);
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--text);
  }

  .play[data-variant="row"] {
    width: 150px;
    height: 36px;
    padding: 0 16px;
    border-radius: 999px;
    font-size: 14px;
  }

  .play[data-variant="row"].retry {
    width: max-content;
    min-width: 150px;
    max-width: 200px;
  }

  .play[data-variant="wide"] {
    min-width: 0;
    max-width: clamp(150px, 20cqi, 196px);
    height: 42px;
    padding: 0 28px;
    border-radius: var(--radius-md);
    font-size: 15.5px;
    flex: 1 1 130px;
  }

  .play[data-variant="wide"].retry {
    flex-basis: max-content;
    max-width: 204px;
    padding-inline: 16px;
  }

  .play[data-variant="wide"].running {
    background: rgb(255 255 255 / 0.16);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.25);
    color: #ffffff;
  }

  .play[data-variant="detail"] {
    gap: 9px;
    min-width: var(--play-width);
    max-width: 100%;
    height: 46px;
    padding: 0 12px;
    border-radius: 999px;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.22),
      0 10px 24px -10px color-mix(in srgb, var(--accent) 80%, transparent);
    font-size: 15.5px;
  }

  .play[data-variant="detail"]:is(.running, .loading) {
    font-size: 14px;
  }

  .play.loading:has(.percent) {
    gap: 6px;
    padding-inline: 8px;
    font-size: 13.5px;
  }

  .play[data-variant="detail"].loading {
    width: var(--play-width);
  }

  [data-variant="detail"] .glyph {
    width: 15px;
    height: 15px;
  }

  .play[data-variant="detail"].running {
    background: var(--danger);
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.2),
      0 10px 24px -12px var(--danger);
    color: #ffffff;
  }

  .play:hover:enabled:where(:not(.running)) {
    background: var(--accent-hover);
  }

  .play[data-variant="detail"].running:hover:enabled {
    background: var(--danger-hover);
  }

  :global([data-motion="on"]) .glyph {
    transition: translate 290ms var(--spring);
  }

  :global([data-motion="on"]) .play:hover:enabled:not(.running, .loading) .glyph {
    translate: 1.5px 0;
  }

  .play:active:not(:disabled) {
    transform: scale(0.97);
    transition-duration: 90ms;
  }
</style>
