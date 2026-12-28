<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount, tick } from "svelte";
  import { innerHeight, innerWidth } from "svelte/reactivity/window";
  import { api, type Instance } from "#lib/api.ts";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import ContextMenu, { type MenuItem } from "#lib/components/ContextMenu.svelte";
  import CreateInstanceDialog from "#lib/components/CreateInstanceDialog.svelte";
  import EditInstanceDialog from "#lib/components/EditInstanceDialog.svelte";
  import ExternalImportDialog from "#lib/components/ExternalImportDialog.svelte";
  import ImportStatus from "#lib/components/ImportStatus.svelte";
  import InstanceCard from "#lib/components/InstanceCard.svelte";
  import LibraryStatus from "#lib/components/LibraryStatus.svelte";
  import PackDownloads from "#lib/components/PackDownloads.svelte";
  import Select from "#lib/components/Select.svelte";
  import ShareDialog from "#lib/components/ShareDialog.svelte";
  import { instanceHref } from "#lib/history.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { fold } from "#lib/list-motion.ts";
  import { canExportPack } from "#lib/pack-file.ts";
  import { revealView } from "#lib/page-motion.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { selectionMotion } from "#lib/selection-motion.ts";
  import { shortcutIcon } from "#lib/shortcut-icon.ts";
  import { DeferredRows } from "#lib/state/deferred-rows.svelte.ts";
  import { InstanceList } from "#lib/state/instance-list.svelte.ts";
  import {
    deleteInstance,
    duplicateInstance,
    filesBusy,
    library,
    loadInstances,
    play,
    stop,
  } from "#lib/state/instances.svelte.ts";
  import { importArchives, serverImports } from "#lib/state/server-imports.svelte.ts";
  import {
    type InstanceView,
    SORT_ORDERS,
    settings,
    togglePinned,
  } from "#lib/state/settings.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import { goto, snapshot } from "$app/navigation";

  let choosing = $state(false);
  let creating = $state(false);
  let selected = $state<Instance | null>(null);
  let menuAt = $state<{ x: number; y: number } | null>(null);
  let editing = $state(false);
  let sharing = $state(false);
  let deleting = $state(false);
  const list = new InstanceList();
  const cards = new DeferredRows(".scroll", "article", 500);
  let scroll = $state<HTMLDivElement>();
  const firstScreen = $derived.by(() => {
    const height = innerHeight.current ?? 580;
    if (settings.instanceView === "list") return Math.ceil(height / 74) + 2;
    return Math.ceil((innerWidth.current ?? 900) / 240) * Math.ceil(height / 205);
  });

  snapshot({
    id: "instance-library",
    capture: () => ({ query: list.query, top: scroll?.scrollTop ?? 0 }),
    restore: ({ query, top }) => {
      list.query = query;
      void tick().then(() => scroll?.scrollTo(0, top));
    },
  });

  const menu = $derived.by((): MenuItem[] => {
    const instance = selected;
    if (!instance) {
      return [];
    }
    const status = library.launches.get(instance.id)?.status;
    const busy = filesBusy(instance.id);
    return [
      status === "running"
        ? {
            label: t("instances.stop"),
            icon: UI_ICONS.stop,
            action: () => stop(instance.id),
          }
        : {
            label: t("instances.play"),
            icon: UI_ICONS.play,
            disabled: busy,
            action: () => play(instance.id),
          },
      {
        label: t("instances.open"),
        icon: UI_ICONS.open,
        action: () => goto(instanceHref(instance.id)),
      },
      {
        label: t("instances.openFolder"),
        icon: UI_ICONS.folder,
        action: () => api.openInstanceFolder(instance.id),
      },
      {
        label: settings.pinned.includes(instance.id) ? t("instances.unpin") : t("instances.pin"),
        icon: UI_ICONS.pin,
        action: () => togglePinned(instance.id),
      },
      { label: t("instances.edit"), icon: UI_ICONS.edit, action: () => (editing = true) },
      {
        label: t("instances.duplicate"),
        icon: UI_ICONS.copy,
        disabled: busy,
        action: () => duplicateInstance(instance, t("instances.copyName", { name: instance.name })),
      },
      ...(canExportPack(instance.loader)
        ? [
            {
              label: t("instance.share"),
              icon: UI_ICONS.share,
              disabled: busy,
              action: () => (sharing = true),
            },
          ]
        : []),
      {
        label: t("instances.shortcut"),
        icon: UI_ICONS.shortcut,
        action: async () => api.createShortcut(instance, await shortcutIcon(instance)),
      },
      {
        label: t("instances.delete"),
        icon: UI_ICONS.delete,
        danger: true,
        disabled: status === "running",
        action: () => (deleting = true),
      },
    ];
  });

  const sortOptions = $derived(
    SORT_ORDERS.map((value) => ({ value, label: t(`instances.sorts.${value}`) })),
  );

  function changeView(view: InstanceView) {
    if (settings.instanceView === view) return;
    settings.instanceView = view;
    if (scroll) revealView(scroll, { distance: 6, duration: 240 });
  }

  const slideView = selectionMotion();
  const VIEWS: { value: InstanceView; icon: string }[] = [
    { value: "grid", icon: "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z" },
    { value: "list", icon: "M4.5 6.5h15M4.5 12h15M4.5 17.5h15" },
  ];

  function showMenu(instance: Instance, x: number, y: number) {
    selected = instance;
    menuAt = { x, y };
  }

  onMount(() => {
    void loadInstances();
  });

  async function chooseImport() {
    if (choosing) return;
    choosing = true;
    try {
      const paths = await open({
        multiple: true,
        filters: [{ name: t("instances.packFiles"), extensions: ["mrpack", "zip"] }],
      });
      if (paths) void importArchives(paths, (files) => library.imports.fromFiles(files));
    } catch (error) {
      library.imports.fail(t("instances.import"), error);
    } finally {
      choosing = false;
    }
  }
</script>

{#snippet groupLabel(name: string | null, count: number)}
  {name ?? t("instances.ungrouped")}
  <span class="count">{count}</span>
{/snippet}

<section class="page">
  <header>
    <div class="heading">
      <h1 class="page-title">{t("instances.title")}</h1>
      {#if list.played}
        {const total = $derived(t("instances.playTime", { time: list.played.time }))}
        {const summary = $derived(
          library.instances.length > 1 ? t("instances.totalPlayTime", list.played) : total,
        )}
        <p
          class="played"
          {@attach overflowTooltip(summary, summary === total ? undefined : ".full")}
        >
          <span class="full">{summary}</span>
          <span class="short">{total}</span>
        </p>
      {/if}
    </div>
    <div class="actions">
      <PackDownloads />
      <button
        type="button"
        class="pill-button"
        aria-haspopup="dialog"
        onclick={() => library.external.scan()}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.copy} /></svg>
        {t("externalImport.button")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={choosing || serverImports.checking}
        onclick={chooseImport}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 4.5v10M8 10.5l4 4 4-4M5 19.5h14" />
        </svg>
        {t("instances.import")}
      </button>
      {#if library.instances.length > 0}
        <button type="button" class="pill-button primary" onclick={() => (creating = true)}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
          {t("instances.create")}
        </button>
      {/if}
    </div>
  </header>

  <ImportStatus />

  {#if library.loadError || !library.loaded}
    <LibraryStatus />
  {:else if library.instances.length === 0}
    <div class="empty reveal">
      <img class="island" src="/covers/haven.svg" alt="" width="276" height="156">
      <h2>{t("instances.empty")}</h2>
      <p>{t("instances.emptyHint")}</p>
      <div class="empty-actions">
        <a class="pill-button" href="/modpacks">{t("modpacks.title")}</a>
        <button type="button" class="pill-button primary" onclick={() => (creating = true)}>
          {t("instances.create")}
        </button>
      </div>
    </div>
  {:else}
    <div class="filters">
      <label class="search">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d={UI_ICONS.search} />
        </svg>
        <input
          type="search"
          data-search
          bind:value={list.query}
          aria-keyshortcuts="Control+F"
          spellcheck="false"
          oninput={() => scroll?.scrollTo(0, 0)}
          placeholder={t("instances.search")}
          aria-label={t("instances.search")}
        >
        {#if !list.query}
          <kbd>Ctrl F</kbd>
        {/if}
      </label>
      <div class="sort">
        <Select bind:value={settings.sort} options={sortOptions} />
      </div>
      <fieldset class="views">
        <legend class="sr-only">{t("instances.view")}</legend>
        {#each VIEWS as view (view.value)}
          <button
            type="button"
            aria-pressed={settings.instanceView === view.value}
            aria-label={t(`instances.views.${view.value}`)}
            {@attach tooltip(t(`instances.views.${view.value}`))}
            onclick={() => changeView(view.value)}
          >
            <span
              class="selection-mark"
              aria-hidden="true"
              {@attach slideView(settings.instanceView === view.value)}
            ></span>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={view.icon} /></svg>
          </button>
        {/each}
      </fieldset>
    </div>

    <div class="scroll" bind:this={scroll} {@attach scrollFade} onfocusin={cards.prepareNeighbours}>
      {#if library.loaded && list.groups.length === 0}
        <p class="status" role="status">{t("instances.nothingFound")}</p>
      {/if}
      {#each list.groups as [name, instances] (name)}
        {const collapsed = $derived(list.collapsed(name))}
        {#if list.searching}
          <div class="group group-heading reveal">
            {@render groupLabel(name, instances.length)}
          </div>
        {:else}
          <button
            type="button"
            class="group"
            aria-expanded={!collapsed}
            onclick={() => list.toggleGroup(name)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4" /></svg>
            {@render groupLabel(name, instances.length)}
          </button>
        {/if}
        {#if !collapsed}
          <div
            class={["grid", "reveal", { list: settings.instanceView === "list" }]}
            transition:fold={{ edge: 48 }}
          >
            {#each instances as instance, index (instance.id)}
              {const eager = $derived(index < firstScreen || index === instances.length - 1)}
              {const deferred = $derived(eager ? null : cards.defer())}
              {#if deferred && !deferred.ready}
                <div class="pending-card" {@attach deferred.observe}>{instance.name}</div>
              {:else}
                <InstanceCard
                  {instance}
                  launch={library.launches.get(instance.id)}
                  onmenu={(x, y) => showMenu(instance, x, y)}
                  variant={settings.instanceView === "list"
                    ? "row"
                    : instance.id === list.featured
                      ? "wide"
                      : "card"}
                />
              {/if}
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {/if}
</section>

<CreateInstanceDialog bind:open={creating} />
<ExternalImportDialog />
<ContextMenu items={menu} bind:position={menuAt} />
{#if selected}
  <EditInstanceDialog instance={selected} bind:open={editing} />
  <ShareDialog instance={selected} bind:open={sharing} />
  {const instance = $derived(selected)}
  <ConfirmDialog
    bind:open={deleting}
    title={t("delete.title", { name: instance.name })}
    message={t("delete.message")}
    confirmLabel={t("delete.confirm")}
    onconfirm={() => deleteInstance(instance)}
  />
{/if}

<style>
  .page {
    container: home / inline-size;
    padding-inline: 4px 8px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding-top: 8px;
  }

  .page-title {
    flex: none;
    font-size: clamp(32px, 3.4cqi, 40px);
    line-height: 1.05;
  }

  .actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
  }

  .actions .pill-button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 18px;
    font-size: 14.5px;
  }

  .actions .pill-button:where(:not(.primary)) {
    padding-inline: 12px;
  }

  .actions .pill-button:where(:not(.primary, :hover, :focus-visible)) {
    background: transparent;
    box-shadow: none;
  }

  .actions svg,
  .search svg,
  .views svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .heading {
    display: flex;
    align-items: center;
    gap: 18px;
    min-width: 0;
  }

  .short {
    display: none;
  }

  .played {
    margin: 3px 0 0;
    padding-left: 17px;
    overflow: hidden;
    border-left: 1px solid var(--border);
    color: var(--text-2);
    font-size: 14px;
    font-weight: 550;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status {
    margin: -8px 0 0;
    color: var(--text-muted);
  }

  .filters {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .search {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    max-width: 600px;
    height: 40px;
    padding: 0 8px 0 16px;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text-muted);
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-weight: 650;
    outline: none;
  }

  .search input::placeholder {
    color: var(--text-2);
    opacity: 1;
  }

  .search input::-webkit-search-cancel-button {
    cursor: pointer;
  }

  .search:focus-within {
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 2px var(--accent);
  }

  kbd {
    flex: none;
    padding: 2px 7px;
    border-radius: 6px;
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--text-2);
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 750;
  }

  .sort {
    width: clamp(194px, 23cqi, 212px);
    margin-left: auto;
  }

  .sort :global(.field) {
    height: 40px;
    padding: 0 14px 0 18px;
    border: none;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    font-weight: 700;
  }

  .sort :global(.field.open) {
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 2px var(--accent);
  }

  .views {
    display: flex;
    isolation: isolate;
    gap: 2px;
    padding: 4px;
    border: none;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
  }

  .views button {
    position: relative;
    display: grid;
    place-items: center;
    width: 38px;
    height: 32px;
    padding: 0;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease);
  }

  .views button:hover {
    color: var(--text);
  }

  .views button[aria-pressed="true"] {
    color: var(--accent-fg);
  }

  .views button[aria-pressed="true"] .selection-mark {
    visibility: visible;
  }

  /* Keep the scrollbar and focus rings clear of the cards. */
  .scroll {
    flex: 1;
    min-height: 0;
    margin: -14px -20px -24px;
    overflow-y: auto;
    scrollbar-gutter: stable;
    padding: 14px 20px 24px;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 24px;
    margin: 0;
    padding: 0;
    border: none;
    background: none;
    color: var(--text-2);
    font-size: 14.5px;
    font-weight: 750;
  }

  button.group:hover {
    color: var(--text);
  }

  .group-heading {
    padding-inline-start: 24px;
  }

  :global(.app.wallpaper) :is(.group, .status) {
    width: fit-content;
    max-width: 100%;
    padding-inline: 6px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--surface-solid) 83%, transparent);
    color: var(--text);
  }

  :global(.app.wallpaper) button.group:hover {
    background: var(--surface-solid);
  }

  .count {
    display: grid;
    place-items: center;
    min-width: 24px;
    min-height: 20px;
    padding-inline: 8px;
    border-radius: 999px;
    background: var(--field);
    color: var(--text-muted);
    font-size: 12px;
  }

  :global(.app.wallpaper) .count {
    color: var(--text-2);
  }

  .group svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 240ms var(--ease);
  }

  .group[aria-expanded="false"] svg {
    transform: rotate(-90deg);
  }

  .grid {
    display: grid;
    margin-top: 9px;
    overflow-clip-margin: 4px;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 240px), 1fr));
    gap: 16px;
    container: collection / inline-size;
    grid-auto-rows: minmax(230px, auto);
  }

  .grid.list {
    grid-template-columns: 1fr;
    grid-auto-rows: minmax(66px, auto);
    gap: 8px;
  }

  .pending-card {
    display: grid;
    place-items: center;
    min-width: 0;
    overflow: hidden;
    border-radius: var(--radius-lg);
    background: var(--panel-bg);
    color: var(--text-2);
    white-space: nowrap;
  }

  .grid + .group,
  .group + .group {
    margin-top: 22px;
  }

  .empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: safe center;
    gap: 6px;
    min-height: 0;
    padding-bottom: 8vh;
    overflow-y: auto;
    text-align: center;
  }

  .island {
    width: auto;
    height: clamp(96px, 22vh, 174px);
    margin-bottom: 8px;
  }

  .empty h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 25px;
    font-weight: var(--display-weight);
  }

  .empty p {
    max-width: 360px;
    margin: 0;
    color: var(--text-2);
    font-size: 15px;
    line-height: 1.5;
    text-wrap: balance;
  }

  :global(.app.wallpaper) .empty :is(h2, p) {
    text-shadow:
      0 1px 3px var(--background),
      0 0 8px color-mix(in srgb, var(--background) 72%, transparent);
  }

  :global(.app.wallpaper) .empty p {
    color: color-mix(in srgb, var(--text) 75%, var(--text-2));
  }

  .empty-actions {
    display: flex;
    justify-content: center;
    gap: 10px;
    margin-top: 14px;
  }

  .empty-actions .pill-button {
    height: 40px;
    padding-inline: 20px;
  }

  a.pill-button {
    display: grid;
    place-items: center;
    color: inherit;
    text-decoration: none;
  }

  @media (height <= 680px) {
    .page {
      gap: 12px;
    }

    header {
      padding-top: 6px;
    }

    .scroll {
      margin-top: -12px;
      padding-top: 12px;
    }

    .grid:not(.list) {
      grid-auto-rows: minmax(205px, auto);
      gap: 14px;
    }
  }

  @container home (width < 1180px) {
    .short {
      display: inline;
    }

    .full {
      display: none;
    }
  }

  @container home (width <= 760px) {
    header {
      gap: 12px;
      padding-top: 6px;
    }

    .heading {
      flex: none;
    }

    .actions {
      flex-shrink: 1;
    }

    .actions .pill-button {
      gap: 4px;
      padding: 0 14px;
      font-size: 14px;
    }

    .played,
    kbd {
      display: none;
    }
  }

  @container home (width < 700px) {
    .actions {
      gap: 6px;
    }

    .actions .pill-button:not(.primary) {
      padding-inline: 8px;
    }

    .actions .pill-button:not(.primary) svg {
      display: none;
    }
  }

  @container home (width <= 500px) {
    header,
    .filters {
      flex-wrap: wrap;
    }

    .actions {
      justify-content: flex-start;
    }

    .search {
      flex-basis: 100%;
      max-width: none;
    }

    .sort {
      width: min(220px, calc(100% - 100px));
      margin: 0 auto 0 0;
    }
  }
</style>
