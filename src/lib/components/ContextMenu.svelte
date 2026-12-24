<script lang="ts" module>
  export interface MenuItem {
    label: string;
    icon: string;
    action: () => void;
    danger?: boolean;
    disabled?: boolean;
  }

  const TOGGLE_WINDOW_MS = 500;

  let closedBy: { target: Node; at: number } | null = null;

  /**
   * Whether the menu was just closed by pressing `trigger`. The press closes the menu before the
   * click arrives, so the trigger checks this to close it instead of opening it again.
   */
  export function closedJustNowBy(trigger: Element): boolean {
    const last = closedBy;
    closedBy = null;
    return (
      last !== null &&
      performance.now() - last.at < TOGGLE_WINDOW_MS &&
      trigger.contains(last.target)
    );
  }
</script>

<script lang="ts">
  import { navigateMenu } from "#lib/menu.ts";
  import { withErrorToast } from "#lib/notify.ts";
  import { mountPopup, popup } from "#lib/popup.ts";

  let {
    items,
    position = $bindable(),
  }: { items: MenuItem[]; position: { x: number; y: number } | null } = $props();

  const MARGIN = 8;
  let trigger: HTMLElement | null = null;

  let menu = $state<HTMLDivElement>();
  let placed = $state({ x: 0, y: 0 });

  $effect(() => {
    if (!position || !menu) {
      return;
    }
    // Keep the menu inside the window when opened near an edge.
    const rect = menu.getBoundingClientRect();
    placed = {
      x: Math.max(MARGIN, Math.min(position.x, window.innerWidth - rect.width - MARGIN)),
      y: Math.max(MARGIN, Math.min(position.y, window.innerHeight - rect.height - MARGIN)),
    };
    const focused = document.activeElement;
    if (focused instanceof HTMLElement && !menu.contains(focused)) trigger = focused;
    menu.querySelector<HTMLButtonElement>("button:enabled")?.focus({ preventScroll: true });

    const close = (event: Event) => {
      if (event.target instanceof Node && menu?.contains(event.target)) {
        return;
      }
      if (event.type === "pointerdown" && event.target instanceof Node) {
        closedBy = { target: event.target, at: performance.now() };
      }
      position = null;
    };
    const resized = () => dismiss();
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("wheel", close, true);
    window.addEventListener("focusin", close);
    window.addEventListener("blur", close);
    window.addEventListener("resize", resized);
    return () => {
      window.removeEventListener("pointerdown", close, true);
      window.removeEventListener("wheel", close, true);
      window.removeEventListener("focusin", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", resized);
      trigger = null;
    };
  });

  function dismiss() {
    position = null;
    trigger?.focus({ preventScroll: true });
  }

  function run(item: MenuItem) {
    dismiss();
    void withErrorToast(item.label, item.action);
  }
</script>

{#if position}
  <div
    class="menu"
    transition:popup
    role="menu"
    tabindex="-1"
    bind:this={menu}
    style:left="{placed.x}px"
    style:top="{placed.y}px"
    onkeydown={(event) => navigateMenu(event, dismiss)}
    {@attach mountPopup}
  >
    {#each items as item (item.label)}
      <button
        type="button"
        role="menuitem"
        class={{ danger: item.danger }}
        disabled={item.disabled}
        onclick={() => run(item)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={item.icon} /></svg>
        {item.label}
      </button>
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 50;
    display: grid;
    min-width: 200px;
    max-width: calc(100vw - 16px);
    max-height: calc(100dvh - 16px);
    overflow-y: auto;
    padding: 5px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.22);
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    font-size: 13px;
    text-align: left;
    transition: background-color 115ms var(--ease);
  }

  button:disabled {
    opacity: 0.45;
  }

  button:focus-visible,
  button:hover:enabled {
    outline: none;
    background: var(--field);
  }

  .danger {
    color: var(--danger-text);
  }

  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
