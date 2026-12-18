<script lang="ts">
  import type { Instance } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import {
    activity,
    type LaunchState,
    play,
    resumePack,
    stop,
  } from "#lib/state/instances.svelte.ts";
  import MoonPhase from "./MoonPhase.svelte";

  let {
    instance,
    launch,
    variant,
    world = "",
  }: {
    instance: Instance;
    launch: LaunchState | undefined;
    variant: "card" | "wide" | "row" | "detail";
    world?: string;
  } = $props();

  const id = $derived(instance.id);
  const running = $derived(launch?.status === "running");
  const pending = $derived(!running && instance.pack?.installing);
  const stopping = $derived(launch?.status === "running" && launch.stopping === true);
  const busy = $derived(running ? null : activity(id));
</script>

<button
  type="button"
  class={["play", { running, loading: !!busy }]}
  data-variant={variant}
  disabled={stopping || (busy !== null && !busy.background)}
  onclick={() =>
    pending ? resumePack(instance) : running ? stop(id) : play(id, null, world || null)}
>
  {#if busy}
    <span
      class="progress"
      aria-hidden="true"
      style:transform={`translateX(${busy.percent - 100}%)`}
    ></span>
  {/if}
  {#if busy && !busy.background}
    <MoonPhase percent={busy.percent} />
  {:else if pending}
    <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M20 6v5h-5M20 11a8 8 0 1 0-2 6" fill="none" />
    </svg>
  {:else}
    <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
      <path d={running ? UI_ICONS.stop : UI_ICONS.play} />
    </svg>
  {/if}
  <span class="label">
    {#if running}
      {stopping ? t("instances.stopping") : t("instances.stop")}
    {:else}
      {busy?.label ?? t(pending ? "updates.resumePack" : "instances.play")}
    {/if}
  </span>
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
      filter 140ms var(--ease),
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

  :global([data-motion="on"]) .progress::before {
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

  .play:where([data-variant="card"], [data-variant="row"]):not(
    .running,
    .loading,
    :hover,
    :focus-visible
  ) {
    background: var(--accent-soft);
    box-shadow: none;
    color: var(--accent-fg);
  }

  .play:not([data-variant="detail"]) .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .play[data-variant="wide"] {
    min-width: 0;
    max-width: 240px;
    height: 42px;
    padding: 0 28px;
    border-radius: 999px;
    font-size: 15.5px;
    flex: 1 1 130px;
  }

  .play[data-variant="wide"].running {
    background: rgb(255 255 255 / 0.16);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.25);
    color: #ffffff;
  }

  .play[data-variant="detail"] {
    gap: 9px;
    min-width: 172px;
    height: 46px;
    padding: 0 28px;
    border-radius: 999px;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.22),
      0 10px 24px -10px color-mix(in srgb, var(--accent) 80%, transparent);
    font-size: 15.5px;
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

  .play:hover:not(:disabled) {
    filter: brightness(1.08);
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
