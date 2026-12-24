<script lang="ts" generics="T extends string">
  import { tick } from "svelte";
  import { mountPopup, popup } from "#lib/popup.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";

  type Props = { options: { value: T; label: string }[]; id?: string; placeholder?: string } & (
    | { multiple?: false; value: T }
    | { multiple: true; value: T[] }
  );

  let { value = $bindable(), options, id, placeholder = "", multiple = false }: Props = $props();
  const uid = $props.id();
  const listId = `${uid}-options`;

  const GAP = 6;
  const ROW_HEIGHT = 32;
  const LIST_PADDING = 12;
  const MAX_HEIGHT = 9 * ROW_HEIGHT + LIST_PADDING;

  let button: HTMLButtonElement;
  let list = $state<HTMLDivElement>();
  let open = $state(false);
  let highlighted = $state.raw<T>();
  const active = $derived(options.findIndex((option) => option.value === highlighted));
  let typed = "";
  let typedAt = 0;
  let placement = $state({ left: 0, top: 0, width: 0, maxHeight: MAX_HEIGHT, above: false });

  const chosen = $derived(options.filter((option) => isChosen(option.value)));
  const label = $derived.by(() => {
    const first = chosen[0];
    if (!first) return placeholder;
    return chosen.length === 1 ? first.label : `${first.label} +${chosen.length - 1}`;
  });

  const singleSelect = $derived(
    multiple
      ? {}
      : {
          role: "combobox" as const,
          "aria-label": id ? undefined : label,
          "aria-activedescendant": open && options[active] ? `${listId}-${active}` : undefined,
        },
  );

  function isChosen(option: T): boolean {
    return Array.isArray(value) ? value.includes(option) : value === option;
  }

  $effect(() => {
    if (open && active < 0) open = false;
  });

  $effect(() => {
    if (!open) return;
    const close = () => {
      open = false;
    };
    const closeOutside = ({ target }: Event) => {
      if (!(target instanceof Node) || (!button.contains(target) && !list?.contains(target)))
        close();
    };
    window.addEventListener("pointerdown", closeOutside, true);
    window.addEventListener("scroll", closeOutside, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("pointerdown", closeOutside, true);
      window.removeEventListener("scroll", closeOutside, true);
      window.removeEventListener("resize", close);
    };
  });

  async function show() {
    if (options.length === 0) {
      return;
    }
    const rect = button.getBoundingClientRect();
    const below = window.innerHeight - rect.bottom - GAP * 2;
    const above = rect.top - GAP * 2;
    const preferred = Math.min(MAX_HEIGHT, options.length * ROW_HEIGHT + LIST_PADDING);
    const flip = below < preferred && above > below;
    placement = {
      left: rect.left,
      width: rect.width,
      top: flip ? rect.top - GAP : rect.bottom + GAP,
      maxHeight: Math.min(MAX_HEIGHT, flip ? above : below),
      above: flip,
    };
    highlighted = chosen[0]?.value ?? options[0]?.value;
    typed = "";
    open = true;
    await tick();
    scrollToActive();
  }

  function toggle() {
    if (open) {
      open = false;
    } else {
      void show();
    }
  }

  function choose(index: number) {
    const option = options[index]?.value;
    if (option === undefined) {
      return;
    }
    if (Array.isArray(value)) {
      value = isChosen(option) ? value.filter((item) => item !== option) : [...value, option];
      return;
    }
    value = option;
    open = false;
    button.focus();
  }

  function scrollToActive() {
    list?.children[active]?.scrollIntoView({ block: "nearest" });
  }

  function findOption(key: string) {
    const now = performance.now();
    const letter = key.toLocaleLowerCase();
    typed = now - typedAt > 700 || typed === letter ? letter : typed + letter;
    typedAt = now;
    const start = active + (typed.length === 1 ? 1 : 0);
    for (let offset = 0; offset < options.length; offset++) {
      const option = options[(start + offset) % options.length];
      if (option?.label.toLocaleLowerCase().startsWith(typed)) {
        highlighted = option.value;
        scrollToActive();
        return;
      }
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (
      event.isComposing ||
      event.defaultPrevented ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey
    )
      return;
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) {
        event.preventDefault();
        void show();
      }
      return;
    }
    const positions: Record<string, number> = {
      ArrowDown: active + 1,
      ArrowUp: active - 1,
      PageDown: active + 8,
      PageUp: active - 8,
      Home: 0,
      End: options.length - 1,
    };
    const position = positions[event.key];
    if (typeof position === "number") {
      event.preventDefault();
      highlighted = options[Math.min(options.length - 1, Math.max(0, position))]?.value;
      scrollToActive();
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      choose(active);
    } else if (event.key === "Escape" || event.key === "Tab") {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
      }
      open = false;
    } else if (event.key.length === 1) {
      event.preventDefault();
      findOption(event.key);
    }
  }
</script>

<button
  bind:this={button}
  {id}
  type="button"
  class={["field", { open }]}
  disabled={options.length === 0}
  {...singleSelect}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={open ? listId : undefined}
  onclick={toggle}
  {onkeydown}
>
  <span class={{ placeholder: chosen.length === 0 }}>{label}</span>
  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4" /></svg>
</button>

{#if open}
  <!-- The fade masks the scrolling part only, so the list's background stays opaque. -->
  <div
    class={["list", { above: placement.above }]}
    transition:popup={placement.above ? 4 : -4}
    {@attach mountPopup}
    style:left="{placement.left}px"
    style:top="{placement.top}px"
    style:width="{placement.width}px"
  >
    <div
      id={listId}
      class="options"
      {@attach scrollFade}
      bind:this={list}
      role="listbox"
      aria-label={label}
      aria-multiselectable={multiple}
      style:max-height="{placement.maxHeight - 2}px"
    >
      {#each options as option, index (option.value)}
        <div
          id={`${listId}-${index}`}
          role="option"
          tabindex="-1"
          aria-selected={isChosen(option.value)}
          class={{ active: index === active }}
          onpointerenter={() => (highlighted = option.value)}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => choose(index)}
          {onkeydown}
        >
          {option.label}
          {#if isChosen(option.value)}
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" /></svg>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    height: 36px;
    padding: 0 10px 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    font-size: 14px;
    text-align: left;
    cursor: pointer;
  }

  .field span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .field .placeholder {
    color: var(--text-muted);
  }

  .field:disabled {
    cursor: default;
  }

  .field:hover:enabled {
    border-color: color-mix(in srgb, var(--text) 20%, transparent);
  }

  .field.open {
    border-color: var(--accent);
  }

  .field svg {
    flex: none;
    transition: transform 150ms var(--ease);
  }

  .field.open svg {
    transform: rotate(180deg);
  }

  .list {
    position: fixed;
    z-index: 100;
    margin: 0;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.25);
  }

  .list.above {
    transform: translateY(-100%);
  }

  .options {
    padding: 5px;
    overflow-y: auto;
  }

  [role="option"] {
    transition:
      background-color 115ms var(--ease),
      color 140ms var(--ease);
    display: flex;
    overflow-wrap: anywhere;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    color: var(--text);
    font-size: 14px;
    cursor: pointer;
  }

  [role="option"].active {
    background: var(--field);
  }

  [role="option"][aria-selected="true"] {
    color: var(--accent-fg);
    font-weight: 750;
  }
</style>
