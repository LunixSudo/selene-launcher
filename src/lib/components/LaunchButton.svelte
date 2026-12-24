<script lang="ts">
  import type { Instance } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import {
    activity,
    type LaunchState,
    play,
    prepare,
    resumePack,
    stop,
  } from "#lib/state/instances.svelte.ts";
  import LaunchControl from "./LaunchControl.svelte";

  let {
    instance,
    launch,
    variant,
    describedBy,
    world = "",
  }: {
    instance: Instance;
    launch: LaunchState | undefined;
    variant: "card" | "wide" | "row" | "detail";
    describedBy?: string;
    world?: string;
  } = $props();

  const id = $derived(instance.id);
  const running = $derived(launch?.status === "running");
  const pending = $derived(!running && instance.pack?.installing);
  const retryDownload = $derived(launch?.status === "failed" && launch.background);
  const retry = $derived(
    launch?.status === "failed" &&
      !launch.background &&
      !launch.server &&
      launch.world === (world || null),
  );
  const stopping = $derived(launch?.status === "running" && launch.stopping === true);
  const busy = $derived(running ? null : activity(id));
  const label = $derived.by(() => {
    if (running) return t(stopping ? "instances.stopping" : "instances.stop");
    if (busy?.background) return t("instances.play");
    return (
      busy?.label ??
      t(
        pending
          ? "updates.resumePack"
          : retry || retryDownload
            ? "account.retry"
            : "instances.play",
      )
    );
  });
</script>

<LaunchControl
  {variant}
  {describedBy}
  {running}
  retry={!!pending || retry || !!retryDownload}
  hint={busy?.background
    ? t("launch.playWhenReady")
    : retryDownload
      ? t("launch.retryDownload")
      : undefined}
  {busy}
  disabled={stopping ||
    (busy !== null && !busy.background) ||
    (launch?.status === "preparing" && !!launch.cancelling)}
  {label}
  onclick={() => {
    if (pending) return resumePack(instance);
    if (running) return stop(id);
    if (retryDownload) return prepare(id);
    return play(id, null, world || null);
  }}
/>
