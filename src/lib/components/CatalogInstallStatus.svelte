<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";

  let {
    status,
    title,
    owner,
  }: {
    status: "checking" | "queued" | "busy";
    title: string;
    owner?: string;
  } = $props();

  const label = $derived(
    status === "queued"
      ? t("catalog.queued")
      : status === "checking"
        ? t("instance.checking")
        : t("instance.adding"),
  );
  const reason = $derived(owner && t("catalog.requiredFor", { name: owner }));
</script>

<div class="install-status" role="status" aria-label={`${label} · ${title}`}>
  <span class={["line", { queued: status === "queued" }]}>
    <svg viewBox="0 0 16 16" aria-hidden="true">
      {#if status === "queued"}
        <circle cx="8" cy="8" r="6" />
        <path d="M8 4.5V8l2.5 1.5" />
      {:else if status === "checking"}
        <circle cx="6.8" cy="6.8" r="4.8" />
        <path d="m10.5 10.5 3.5 3.5" />
      {:else}
        <path d="M8 2v8m-3.5-3.5L8 10l3.5-3.5M2 11v2a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1v-2" />
      {/if}
    </svg>
    {label}
  </span>
  {#if reason}
    <span class="reason" {@attach overflowTooltip(reason)}>{reason}</span>
  {/if}
</div>

<style>
  .install-status {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: center;
    width: 10em;
    max-width: 100%;
    min-height: 34px;
    gap: 2px;
    text-align: center;
    color: var(--accent-fg);
  }

  .line {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-weight: 750;
  }

  .queued {
    color: var(--text-2);
  }

  svg {
    width: 15px;
    height: 15px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.6;
  }

  .reason {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
