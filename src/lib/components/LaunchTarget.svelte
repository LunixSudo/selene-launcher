<script lang="ts">
  import { api, type Instance, type World } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { worldOptions } from "#lib/state/data-pack-worlds.svelte.ts";
  import Select from "./Select.svelte";

  let {
    instance,
    running,
    value = $bindable(""),
    fallback,
  }: {
    instance: Instance;
    running: boolean;
    value: string;
    fallback?: import("svelte").Snippet;
  } = $props();

  const worldTargetId = $props.id();
  const worldInstanceId = $derived(supportsWorldLaunch(instance.version) ? instance.id : null);
  let worlds = $state.raw<World[]>([]);
  const gameMenu = $derived(t("instances.gameMenu"));
  const options = $derived([{ value: "", label: gameMenu }, ...worldOptions(worlds, gameMenu)]);
  const worldTargetLabel = $derived(
    options.find((option) => option.value === value)?.label ?? gameMenu,
  );
  $effect(() => {
    const id = worldInstanceId;
    worlds = [];
    value = "";
    if (!id || running) {
      return;
    }
    let active = true;
    void api.worlds(id).then(
      (list) => {
        if (active) {
          worlds = list;
        }
      },
      () => {},
    );
    return () => {
      active = false;
    };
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

{#if worlds.length > 0 && !running}
  <div class="world-target">
    <label class="sr-only" for={worldTargetId}>
      {t("instances.playTarget", { target: worldTargetLabel })}
    </label>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M3.5 19 9 10.5l3.5 5 2.5-3.5L20.5 19zM16.5 5.5a1.75 1.75 0 1 0 0 3.5 1.75 1.75 0 0 0 0-3.5z"
      />
    </svg>
    <Select id={worldTargetId} bind:value {options} />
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
    border-radius: 999px;
    background: var(--target-fill, var(--surface));
    color: inherit;
    font-weight: 750;
  }

  .world-target :global(.field:hover) {
    background: var(--target-hover, var(--surface-hover));
  }
</style>
