<script lang="ts" generics="T extends string">
  import { selectionMotion } from "#lib/selection-motion.ts";

  let {
    tabs,
    value,
    label,
    panelId,
    onselect,
  }: {
    tabs: readonly { id: T; label: string }[];
    value: T;
    label: string;
    panelId: string;
    onselect: (id: T) => void;
  } = $props();

  const slideTab = selectionMotion();

  function navigate(event: KeyboardEvent, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    let next: number;
    switch (event.key) {
      case "ArrowLeft":
        next = (index + tabs.length - 1) % tabs.length;
        break;
      case "ArrowRight":
        next = (index + 1) % tabs.length;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = tabs.length - 1;
        break;
      default:
        return;
    }
    const selected = tabs[next];
    if (!selected) return;
    event.preventDefault();
    const group = (event.currentTarget as HTMLButtonElement).parentElement;
    group?.querySelectorAll("button")[next]?.focus();
    onselect(selected.id);
  }
</script>

<div class="tabs" role="tablist" aria-label={label}>
  {#each tabs as tab, index (tab.id)}
    <button
      type="button"
      role="tab"
      id={`${panelId}-${tab.id}`}
      aria-controls={panelId}
      aria-selected={value === tab.id}
      tabindex={value === tab.id ? 0 : -1}
      onclick={() => onselect(tab.id)}
      onkeydown={(event) => navigate(event, index)}
    >
      {tab.label}
      <span class="tab-mark" aria-hidden="true" {@attach slideTab(value === tab.id)}></span>
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0 clamp(12px, 2cqi, 28px);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    position: relative;
    min-height: 39px;
    padding: 0 0 6px;
    border: none;
    background: transparent;
    color: var(--text-2);
    font-size: 14.5px;
    font-weight: 750;
    transition: color 150ms var(--ease);
  }

  .tabs button:hover,
  .tabs button[aria-selected="true"] {
    color: var(--text);
  }

  .tab-mark {
    visibility: hidden;
    pointer-events: none;
    transform-origin: left center;
    position: absolute;
    inset: auto 0 -1px;
    height: 3px;
    border-radius: 3px;
    background: var(--accent);
  }

  .tabs button[aria-selected="true"] .tab-mark {
    visibility: visible;
  }

  @container (width < 840px) {
    .tabs button {
      min-height: 34px;
      font-size: 13px;
    }
  }
</style>
