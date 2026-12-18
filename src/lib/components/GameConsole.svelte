<script lang="ts">
  import { tick } from "svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { GameConsoleState } from "#lib/state/game-console.svelte.ts";

  let { instanceId }: { instanceId: string } = $props();

  const log = $derived(new GameConsoleState(instanceId));
  let output = $state<HTMLDivElement>();
  let followTail = true;

  $effect(() => log.connect());

  $effect(() => {
    const current = log;
    if (current.copyStatus !== "copied") return;
    const timer = setTimeout(() => (current.copyStatus = "idle"), 1500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!log.groups.length || !followTail) return;
    void tick().then(() => {
      if (output && followTail) output.scrollTop = output.scrollHeight;
    });
  });

  function onscroll() {
    if (output) followTail = output.scrollHeight - output.scrollTop - output.clientHeight < 24;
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

  <div class="output" bind:this={output} {onscroll} aria-busy={log.loading}>
    {#each log.groups as group (group.number)}
      <div class="line {group.level}">{group.text}</div>
    {:else}
      {#if log.lines.length}
        <p class="empty">{t("logs.noMatch")}</p>
      {:else if !log.failed && !log.loading}
        <p class="empty">{t("logs.empty")}</p>
      {/if}
    {/each}
  </div>
</div>

<style>
  .console {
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
