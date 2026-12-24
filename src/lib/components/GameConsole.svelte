<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { GameConsoleState } from "#lib/state/game-console.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  let { instanceId }: { instanceId: string } = $props();

  const log = $derived(new GameConsoleState(instanceId));
  let output = $state<HTMLDivElement>();
  let followTail = $state(true);
  const levels = ["warn", "error"] as const;

  $effect(() => log.connect());

  $effect(() => {
    const current = log;
    if (current.copyStatus !== "copied") return;
    const timer = setTimeout(() => (current.copyStatus = "idle"), 1500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (log.groups.length && output && followTail) output.scrollTop = output.scrollHeight;
  });

  function onscroll() {
    if (output) followTail = output.scrollHeight - output.scrollTop - output.clientHeight < 24;
  }

  function latest() {
    if (!output) return;
    output.scrollTop = output.scrollHeight;
    output.focus({ preventScroll: true });
    followTail = true;
  }
</script>

<div class="console">
  <div class="controls">
    <input
      type="search"
      data-search
      bind:value={log.filter}
      placeholder={t("logs.filter")}
      aria-label={t("logs.filter")}
    >
    {#each levels as level (level)}
      {const pressed = $derived(log.severity === level)}
      {const label = $derived(t(`logs.${level}`))}
      <button
        type="button"
        class={["pill-button", "count", level]}
        aria-pressed={pressed}
        aria-label={`${label} · ${log.counts[level]}`}
        {@attach tooltip(label)}
        onclick={() => (log.severity = pressed ? "" : level)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          {#if level === "warn"}
            <path
              d="M10.3 4.5a2 2 0 0 1 3.4 0l8 13.5A2 2 0 0 1 20 21H4a2 2 0 0 1-1.7-3zM12 9v5m0 3v.1"
            />
          {:else}
            <circle cx="12" cy="12" r="9" />
            <path d="m9 9 6 6m0-6-6 6" />
          {/if}
        </svg>
        {log.counts[level]}
      </button>
    {/each}
    <button type="button" class="pill-button" onclick={log.copy} disabled={!log.visible.length}>
      {log.copyStatus === "copied" ? t("logs.copied") : t("logs.copy")}
    </button>
    <button
      type="button"
      class="pill-button"
      onclick={log.clear}
      disabled={!log.lines.length || log.loading}
    >
      {t("logs.clear")}
    </button>
  </div>

  {#if log.failed}
    <div class="failure" role="alert">
      {t("logs.readFailed")}
      <button type="button" class="pill-button" onclick={log.load}>{t("account.retry")}</button>
    </div>
  {/if}
  {#if log.copyStatus === "failed"}
    <p class="failure" role="alert">{t("logs.copyFailed")}</p>
  {/if}

  <div
    class="output"
    bind:this={output}
    {onscroll}
    {@attach scrollFade}
    role="log"
    aria-label={t("instance.logs")}
    aria-live="off"
    aria-busy={log.loading}
  >
    <div>
      {#each log.groups as group (group.number)}
        <div class="line {group.level}">{group.text}</div>
      {:else}
        {#if log.lines.length}
          <p class="empty reveal">{t("logs.noMatch")}</p>
        {:else if !log.failed && !log.loading}
          <p class="empty reveal">{t("logs.empty")}</p>
        {/if}
      {/each}
    </div>
  </div>
  {#if !followTail && log.visible.length}
    <button
      type="button"
      class="pill-button latest reveal"
      aria-label={t("logs.latest")}
      {@attach tooltip(t("logs.latest"))}
      onclick={latest}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M12 4v12m-5-5 5 5 5-5M6 20h12" />
      </svg>
    </button>
  {/if}
</div>

<style>
  .console {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    height: 100%;
    min-height: 0;
  }

  .controls,
  .failure {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .count,
  .latest {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 46px;
    padding: 0 10px;
    font-variant-numeric: tabular-nums;
  }

  .count[aria-pressed="true"] {
    background: color-mix(in srgb, currentColor 12%, var(--panel-bg));
    box-shadow: inset 0 0 0 1px currentColor;
  }

  .latest {
    position: absolute;
    right: 20px;
    bottom: 12px;
    min-width: 34px;
    padding: 0;
    border-radius: 50%;
    background: var(--surface);
    backdrop-filter: var(--glass);
  }

  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 36px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }

  .failure {
    justify-content: space-between;
    margin: 0;
    color: var(--danger-text);
    font-size: 14px;
  }

  .output {
    flex: 1;
    min-height: 0;
    padding: 12px 14px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    color: var(--text);
    font-family: "Cascadia Mono", Consolas, ui-monospace, monospace;
    font-size: 12px;
    font-weight: 400;
    line-height: 1.5;
    user-select: text;
  }

  .line {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .warn {
    color: light-dark(#865000, #ffd27a);
  }

  .error {
    color: var(--danger-text);
  }

  .empty {
    margin: 0;
    padding: 24px 0;
    color: var(--text-muted);
    font-family: var(--font-sans);
    text-align: center;
  }
</style>
