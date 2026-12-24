<script lang="ts">
  import { sizeFormatter } from "#lib/format.ts";
  import type { LaunchActivity } from "#lib/state/instances.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import DownloadBar from "./DownloadBar.svelte";

  let { busy, compact = false }: { busy: LaunchActivity; compact?: boolean } = $props();

  const size = $derived(sizeFormatter());
  const transfer = $derived(busy.transfer);
  const bytes = $derived.by(() => {
    if (!transfer || (!transfer.bytesDone && !transfer.bytesTotal)) return "";
    const done = size(transfer.bytesDone);
    if (!transfer.bytesTotal || compact) return done;
    return `${done} / ${size(transfer.bytesTotal)}`;
  });
</script>

<span class={["transfer", { compact }]}>
  <span class="line">
    <span class="label" role="status" {@attach overflowTooltip(busy.label)}>{busy.label}</span>
    {#if bytes}
      <span class="bytes">{bytes}</span>
    {/if}
  </span>
  <DownloadBar label={busy.label} percent={busy.percent || null} />
</span>

<style>
  .transfer {
    display: grid;
    gap: 1px;
    min-width: 0;
    font-size: 12.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .compact .line {
    flex-wrap: nowrap;
  }

  .label {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .bytes {
    flex: none;
    opacity: 0.85;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
</style>
