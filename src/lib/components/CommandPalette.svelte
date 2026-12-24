<script lang="ts">
  import { coverOf, iconOf } from "#lib/appearance.ts";
  import { openModal } from "#lib/dialog.ts";
  import { instanceHref } from "#lib/history.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { sections } from "#lib/navigation.ts";
  import { matchesInstance } from "#lib/state/instance-list.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { ui } from "#lib/state/ui.svelte.ts";
  import { goto } from "$app/navigation";

  interface Entry {
    id: string;
    label: string;
    hint: string;
    href: string;
    icon: string;
    cover?: string;
  }

  const PAGES = [
    ...sections,
    {
      href: "/settings",
      label: "settings.title",
      icon: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5a2 2 0 1 1 0 4 2 2 0 0 1 0-4zM9 15a2 2 0 1 1 0 4 2 2 0 0 1 0-4z",
    },
  ] as const;

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let input: HTMLInputElement;
  let query = $state("");
  let cursor = $state(0);

  const entries = $derived.by((): Entry[] => {
    const wanted = query.trim().toLowerCase();
    const results: Entry[] = [];
    for (const entry of PAGES) {
      const label = t(entry.label);
      if (label.toLowerCase().includes(wanted)) {
        results.push({ ...entry, id: entry.href, label, hint: t("palette.page") });
      }
    }
    for (const instance of library.instances) {
      if (results.length >= 8) break;
      if (wanted && !matchesInstance(instance, wanted)) continue;
      const loader = instance.loader
        ? LOADER_NAMES[instance.loader.loader]
        : t("instances.vanilla");
      results.push({
        id: instance.id,
        label: instance.name,
        hint: `${loader} ${instance.version}`,
        href: instanceHref(instance.id),
        icon: iconOf(instance.icon),
        cover: coverOf(instance.id, instance.cover),
      });
    }
    return results;
  });

  const selected = $derived(Math.min(cursor, entries.length - 1));

  $effect(() => {
    if (ui.paletteOpen) {
      query = "";
      cursor = 0;
      openModal(dialog);
      input.focus();
    } else {
      dialog.close();
    }
  });

  function choose(entry: Entry | undefined) {
    if (entry) {
      ui.paletteOpen = false;
      void goto(entry.href);
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      ui.paletteOpen = false;
    } else if (event.key === "Tab") {
      // The results use the input's active descendant. Keep the single tab stop in the dialog.
      event.preventDefault();
      input.focus();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      cursor = (selected + step + entries.length) % Math.max(1, entries.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      choose(entries[selected]);
    }
  }

  function outside(event: PointerEvent) {
    if (event.target !== dialog || "closedBy" in HTMLDialogElement.prototype) return;
    const rect = dialog.getBoundingClientRect();
    if (
      event.clientX < rect.left ||
      event.clientX > rect.right ||
      event.clientY < rect.top ||
      event.clientY > rect.bottom
    )
      ui.paletteOpen = false;
  }
</script>

<dialog
  bind:this={dialog}
  class="palette"
  aria-label={t("palette.title")}
  closedby="any"
  onclose={(event) => {
    if (!event.currentTarget.open) ui.paletteOpen = false;
  }}
  onpointerup={outside}
>
  <label class="field">
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d={UI_ICONS.search} />
    </svg>
    <input
      bind:this={input}
      bind:value={query}
      oninput={() => (cursor = 0)}
      {onkeydown}
      type="search"
      role="combobox"
      aria-autocomplete="list"
      aria-expanded={entries.length > 0}
      aria-controls={id}
      aria-activedescendant={selected >= 0 ? `${id}-${selected}` : undefined}
      autocomplete="off"
      spellcheck="false"
      data-search
      placeholder={t("palette.placeholder")}
      aria-label={t("palette.placeholder")}
    >
    <kbd>Esc</kbd>
  </label>
  <div {id} class="results" role="listbox" aria-label={t("palette.title")}>
    {#each entries as entry, index (entry.id)}
      <button
        type="button"
        role="option"
        id="{id}-{index}"
        tabindex="-1"
        aria-selected={index === selected}
        class={{ selected: index === selected }}
        onpointermove={() => (cursor = index)}
        onpointerdown={(event) => event.preventDefault()}
        onclick={() => choose(entry)}
      >
        <span class={["icon", { cover: entry.cover }]} style:background={entry.cover}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={entry.icon} /></svg>
        </span>
        <span class="label">{entry.label}</span>
        <span class="hint">{entry.hint}</span>
      </button>
    {/each}
  </div>
  {#if !entries.length}
    <div class="empty" role="status">{t("palette.empty")}</div>
  {/if}
</dialog>

<style>
  .palette::backdrop {
    background: var(--scrim);
    backdrop-filter: none;
  }

  .palette {
    position: fixed;
    inset: calc(var(--titlebar-height) + 40px) 0 auto;
    margin: 0 auto;
    padding: 8px;
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100dvh - var(--titlebar-height) - 48px);
    border: none;
    color: var(--text);
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border),
      0 30px 60px -20px rgb(0 0 0 / 0.6);
    backdrop-filter: var(--glass);
  }

  .field {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 10px 0 16px;
    border-radius: 999px;
    background: var(--field);
    color: var(--text-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 16px;
    outline: none;
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  kbd {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--field);
    box-shadow: 0 0 0 1px var(--border);
    color: var(--text-2);
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 750;
  }

  .results {
    margin: 6px 0 0;
  }

  .results button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 48px;
    padding: 0 12px;
    border: none;
    border-radius: 16px;
    background: transparent;
    text-align: left;
  }

  .results button.selected {
    background: var(--field);
  }

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--field);
    color: var(--text-2);
  }

  .icon.cover {
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.18);
    color: #ffffff;
  }

  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: 15px;
    font-weight: 750;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hint {
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 700;
    text-transform: capitalize;
  }

  .empty {
    padding: 16px;
    color: var(--text-muted);
    text-align: center;
  }
</style>
