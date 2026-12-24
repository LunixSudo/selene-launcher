<script lang="ts">
  import { flip } from "svelte/animate";
  import { fade, fly } from "svelte/transition";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import { dismissToast, type Toast, toasts } from "#lib/state/toasts.svelte.ts";

  const SHOWN_MS = 5000;
  const marks = {
    success: "M5 12.5l4.5 4.5L19 7",
    error: "M12 7v6m0 4h.01M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z",
    info: "M12 7h.01M11 11h1v6h1M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z",
  };

  const duration = $derived(motionEnabled() ? 220 : 0);

  function countdown(id: number) {
    return (node: HTMLElement) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const start = () => {
        clearTimeout(timer);
        timer = setTimeout(() => {
          if (!node.matches(":hover, :focus-within")) dismissToast(id);
        }, SHOWN_MS);
      };
      start();
      node.addEventListener("pointerleave", start);
      node.addEventListener("focusout", start);
      return () => {
        clearTimeout(timer);
        node.removeEventListener("pointerleave", start);
        node.removeEventListener("focusout", start);
      };
    };
  }

  function act(entry: Toast) {
    entry.action?.run();
    dismissToast(entry.id);
  }
</script>

<div class="toaster" aria-live="polite" aria-relevant="additions">
  {#each toasts as entry (entry.id)}
    <div
      class="toast"
      data-kind={entry.kind}
      animate:flip={{ duration }}
      in:fly={{ y: 10, duration, opacity: 0 }}
      out:fade={{ duration: duration ? 140 : 0 }}
      {@attach countdown(entry.id)}
    >
      <span class="mark">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={marks[entry.kind]} /></svg>
      </span>
      <div class="text">
        <strong>{entry.title}</strong>
        <span>{entry.body}</span>
      </div>
      {#if entry.action}
        <button type="button" class="pill-button" onclick={() => act(entry)}>
          {entry.action.label}
        </button>
      {/if}
      <button
        type="button"
        class="icon-button"
        aria-label={t("window.close")}
        onclick={() => dismissToast(entry.id)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>
      </button>
    </div>
  {/each}
</div>

<style>
  .toaster {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 45;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 10px;
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 12px;
    width: min(400px, calc(100vw - 40px));
    padding: 12px 10px 12px 12px;
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border),
      0 20px 40px -18px rgb(0 0 0 / 0.55);
    pointer-events: auto;
    backdrop-filter: var(--glass);
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 12px;
    background: color-mix(in srgb, currentColor 12%, transparent);
    color: var(--accent-fg);
  }

  [data-kind="success"] .mark {
    color: var(--ok);
  }

  [data-kind="error"] .mark {
    color: var(--danger-text);
  }

  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .icon-button svg {
    width: 16px;
    height: 16px;
    stroke-width: 2;
  }

  .text {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  strong {
    font-size: 14.5px;
    font-weight: 800;
  }

  .text span {
    color: var(--text-2);
    font-size: 13px;
    font-weight: 600;
  }
</style>
