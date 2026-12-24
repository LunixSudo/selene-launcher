<script lang="ts">
  import { sizeFormatter } from "#lib/format.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { engines } from "#lib/local-servers.ts";
  import { type ActiveInstall, installHref } from "#lib/state/server-library.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import DisplayName from "./DisplayName.svelte";
  import DownloadBar from "./DownloadBar.svelte";

  let { installation, onopen }: { installation: ActiveInstall; onopen?: () => void } = $props();
  const progress = $derived(installation.progress);
  const label = $derived(s(`${progress.stage}Stage`));
  const size = $derived(sizeFormatter());
  const software = $derived(`${engines[installation.engine]} ${installation.version}`);
  const customName = $derived(
    installation.name !== software && installation.name !== installation.version,
  );
  const title = $derived(customName ? `${installation.name} · ${software}` : software);
</script>

{#snippet serverTitle()}
  {#if customName}
    <span class="server-name"><DisplayName name={installation.name} /></span>
    <span aria-hidden="true"> · </span>
  {/if}
  <span>{software}</span>
{/snippet}

<div class={["progress", { compact: !!onopen }]}>
  {#if onopen}
    <a href={installHref(installation)} onclick={onopen} {@attach overflowTooltip(title)}
      >{@render serverTitle()}</a
    >
  {:else}
    <strong {@attach overflowTooltip(title)}>{@render serverTitle()}</strong>
  {/if}
  <div class="detail">
    <span role="status">{label}</span>
    {#if progress.bytesTotal || progress.bytesDone || progress.percent !== null}
      <span class="amount">
        {#if progress.bytesTotal}
          {size(progress.bytesDone)} / {size(progress.bytesTotal)}
        {:else if progress.bytesDone}
          {size(progress.bytesDone)}
        {/if}
        {#if progress.percent !== null}
          <b>{progress.percent}%</b>
        {/if}
      </span>
    {/if}
  </div>
  {#key progress.stage}
    <DownloadBar {label} percent={progress.percent} />
  {/key}
</div>

<style>
  .progress {
    min-width: 0;
    display: grid;
    gap: 6px;
    flex: 1;
  }
  .compact {
    gap: 3px;
  }
  strong,
  a {
    display: flex;
    gap: 4px;
    align-items: baseline;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-weight: 800;
    color: var(--text);
  }

  .server-name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  a {
    font-size: 14.5px;
    text-decoration: none;
  }
  a:hover {
    text-decoration: underline;
  }
  .detail,
  .amount {
    display: flex;
    align-items: baseline;
    gap: 3px 8px;
  }
  .detail {
    justify-content: space-between;
    flex-wrap: wrap;
    font-size: 13.5px;
    color: var(--text-muted);
    font-weight: 650;
  }
  .compact .detail {
    font-size: 12.5px;
  }
  .amount {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  b {
    color: var(--text);
  }
</style>
