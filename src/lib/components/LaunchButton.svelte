<script lang="ts">
  import type { Instance } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import {
    activity,
    type LaunchState,
    play,
    resumePack,
    stop,
  } from "#lib/state/instances.svelte.ts";
  import LaunchControl from "./LaunchControl.svelte";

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

<LaunchControl
  {variant}
  {running}
  pending={!!pending}
  {busy}
  disabled={stopping || (busy !== null && !busy.background)}
  label={running
    ? t(stopping ? "instances.stopping" : "instances.stop")
    : (busy?.label ?? t(pending ? "updates.resumePack" : "instances.play"))}
  onclick={() =>
    pending ? resumePack(instance) : running ? stop(id) : play(id, null, world || null)}
/>
