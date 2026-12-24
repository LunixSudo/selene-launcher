<script lang="ts">
  import type { Instance } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { type InstanceWorlds, worldOptions } from "#lib/state/instance-worlds.svelte.ts";
  import Select from "./Select.svelte";

  let {
    instance,
    running,
    worlds,
    fallback,
  }: {
    instance: Instance;
    running: boolean;
    worlds: InstanceWorlds;
    fallback?: import("svelte").Snippet;
  } = $props();

  const worldTargetId = $props.id();
  const available = $derived(supportsWorldLaunch(instance.version) && !running);
  const gameMenu = $derived(t("instances.gameMenu"));
  const options = $derived([
    { value: "", label: gameMenu },
    ...worldOptions(worlds.entries ?? [], gameMenu),
  ]);
  const worldTargetLabel = $derived(
    options.find((option) => option.value === worlds.playFolder)?.label ?? gameMenu,
  );

  $effect(() => {
    worlds.watchGame(running);
    if (available) return worlds.connect();
    worlds.playFolder = "";
    return;
  });

  function supportsWorldLaunch(version: string): boolean {
    const release = /^(\d+)\.(\d+)(?:\.\d+)?$/.exec(version);
    if (!release) {
      return false;
    }
    const major = Number(release[1]);
    return major === 1 ? Number(release[2]) >= 20 : major >= 26;
  }
</script>

{#if available && worlds.entries?.length}
  <div class="world-target reveal">
    <label class="sr-only" for={worldTargetId}>
      {t("instances.playTarget", { target: worldTargetLabel })}
    </label>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M3.5 19 9 10.5l3.5 5 2.5-3.5L20.5 19zM16.5 5.5a1.75 1.75 0 1 0 0 3.5 1.75 1.75 0 0 0 0-3.5z"
      />
    </svg>
    <Select id={worldTargetId} bind:value={worlds.playFolder} {options} />
  </div>
{:else}
  {@render fallback?.()}
{/if}

<style>
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .world-target {
    position: relative;
    min-width: min(150px, 100%);
    width: var(--target-width, 220px);
    max-width: 100%;
  }

  .world-target :global(.field) {
    gap: 8px;
    padding-inline: 38px 16px;
  }

  .world-target > svg {
    position: absolute;
    z-index: 1;
    top: 50%;
    left: 15px;
    width: 17px;
    height: 17px;
    transform: translateY(-50%);
    pointer-events: none;
  }

  .world-target :global(.field) {
    height: var(--target-height, 42px);
    border-color: var(--target-edge, var(--border));
    border-radius: var(--target-radius, 999px);
    background: var(--target-fill, var(--surface));
    color: inherit;
    font-weight: 750;
  }

  .world-target :global(.field:hover) {
    background: var(--target-hover, var(--surface-hover));
  }
</style>
