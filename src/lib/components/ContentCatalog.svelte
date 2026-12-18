<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { tick } from "svelte";
  import type { CatalogHit, CatalogSort, ContentKind, Instance, Source } from "#lib/api.ts";
  import { categoryName } from "#lib/categories.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { nearEnd } from "#lib/near-end.ts";
  import { CatalogActions, IRIS } from "#lib/state/catalog-actions.svelte.ts";
  import {
    type CatalogPreviews,
    CatalogSearch,
    projectKey,
  } from "#lib/state/catalog-search.svelte.ts";
  import type { DataPackWorlds } from "#lib/state/data-pack-worlds.svelte.ts";
  import CatalogResult from "./CatalogResult.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import InstallPreviewDialog from "./InstallPreviewDialog.svelte";
  import ProjectDialog from "./ProjectDialog.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import WorldPicker from "./WorldPicker.svelte";

  let {
    instance,
    previews,
    kinds,
    kind: chosenKind = $bindable("mod"),
    worlds,
    oninstall,
  }: {
    instance: Instance;
    previews: CatalogPreviews;
    kinds: ContentKind[];
    kind?: ContentKind;
    worlds: DataPackWorlds;
    oninstall: () => void;
  } = $props();

  const SOURCE_NAMES: Record<Source, string> = { modrinth: "Modrinth", curseforge: "CurseForge" };
  const SOURCES = (Object.keys(SOURCE_NAMES) as Source[]).map((value) => ({
    value,
    label: SOURCE_NAMES[value],
  }));
  const SORTS: CatalogSort[] = ["relevance", "downloads", "newest", "updated"];

  const instanceId = $derived(instance.id);
  const search = $derived(new CatalogSearch(previews));
  let categoryField: HTMLDivElement;
  let shownHit = $state.raw<CatalogHit | null>(null);
  let showing = $state(false);
  const kind = $derived(kinds.includes(chosenKind) ? chosenKind : kinds[0]);
  const kindOptions = $derived(
    kinds.map((value) => ({ value, label: t(`content.kinds.${value}`) })),
  );
  const sortOptions = $derived(
    SORTS.map((value) => ({ value, label: t(`content.sorts.${value}`) })),
  );
  const categoryOptions = $derived(
    search.categories.map((tag) => ({ value: tag.id, label: categoryName(tag.name) })),
  );

  const world = $derived(kind === "dataPack" ? worlds.folder : null);
  const actions = $derived(
    new CatalogActions(instanceId, kind, world, () => oninstall(), search.source),
  );
  const error = $derived(actions.error || search.error);
  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));

  $effect(() => search.loadCategories(kind));
  $effect(() => search.schedule(instance, kind));
  $effect(() => {
    const current = actions;
    void current.refresh();
    return () => current.dispose();
  });

  function showProject(hit: CatalogHit) {
    shownHit = hit;
    showing = true;
  }

  async function retryCategories() {
    const field = categoryField;
    field.focus({ preventScroll: true });
    await search.readCategories(kind);
    await tick();
    if (document.activeElement === field)
      field.querySelector("button")?.focus({ preventScroll: true });
  }
</script>

{#if kinds.length > 1}
  <div class="kinds">
    <Segmented
      bind:value={() => kind, (value) => (chosenKind = value)}
      options={kindOptions}
      name="catalog-kind"
      label={t("instance.catalog")}
    />
  </div>
{/if}

{#if kind === "dataPack"}
  <WorldPicker {worlds} />
{/if}

<div class="search-bar">
  <input
    class="search"
    type="search"
    data-search
    bind:value={search.query}
    aria-label={t("catalog.search")}
    placeholder={t("catalog.search")}
  >
  <Segmented
    bind:value={search.source}
    options={SOURCES}
    name="catalog-source"
    label={t("instance.source")}
  />
</div>

<div class="filters">
  <div class="filter" tabindex="-1" bind:this={categoryField}>
    {#if search.categoriesFailed}
      <button type="button" class="pill-button retry-categories" onclick={retryCategories}>
        {t("content.reloadCategories")}
      </button>
    {:else}
      <Select
        multiple
        bind:value={search.selected}
        options={categoryOptions}
        placeholder={t("content.allCategories")}
      />
    {/if}
  </div>
  <div class="filter">
    <Select bind:value={search.sort} options={sortOptions} />
  </div>
</div>

{#if actions.snapshotError}
  <div class="manual iris" role="alert">
    <p>{t("content.installedFailed")} {actions.snapshotError}</p>
    <button type="button" class="pill-button" onclick={() => actions.readInstalled()}>
      {t("account.retry")}
    </button>
  </div>
{:else if actions.irisError}
  <div class="manual iris" role="alert">
    <p>Iris · {actions.irisError}</p>
    <button type="button" class="pill-button" onclick={() => actions.checkIris()}>
      {t("account.retry")}
    </button>
  </div>
{:else if actions.hasIris === false}
  <div class="manual iris" role="alert">
    <p>{t("content.needIris")}</p>
    <button
      type="button"
      class="pill-button primary"
      disabled={!actions.canChange}
      onclick={() => actions.requestInstall(IRIS, "mod")}
    >
      {t("content.addIris")}
    </button>
  </div>
{/if}

{#if error}
  <p class="error" role="alert">
    {error}
    {#if !actions.error && search.error}
      <button type="button" class="pill-button" onclick={() => search.retry()}>
        {t("account.retry")}
      </button>
    {/if}
  </p>
{/if}

{#if actions.manual.length > 0}
  <div class="manual" role="alert">
    <p>{t("instance.manualDownload")}</p>
    {#each actions.manual as download (download.url)}
      <button type="button" class="link" onclick={() => openUrl(download.url)}>
        {download.title}
      </button>
    {/each}
  </div>
{/if}

{#if !search.loading && search.hits.length === 0 && !error}
  <p class="center">{t("instance.nothingFound")}</p>
{/if}

{#if search.loading && search.hits.length === 0}
  <div class="catalog-results catalog-pending" aria-hidden="true">
    {#each [1, 2, 3] as row (row)}
      <div class="placeholder"><span></span></div>
    {/each}
  </div>
{/if}

{#key search.hits[0]}
  <ul class={["catalog-results", { populated: search.hits.length > 0 }]} aria-busy={search.loading}>
    {#each search.hits as hit (projectKey(hit))}
      {@const status = actions.status(hit)}
      <CatalogResult
        {hit}
        downloads={numberFormat.format(hit.downloads)}
        onshow={() => showProject(hit)}
      >
        <button
          type="button"
          class={["add", { done: status === "done" }]}
          disabled={!actions.canChange}
          onclick={() => (status === "done" ? actions.askRemove(hit) : actions.requestInstall(hit))}
        >
          {#if status === "busy"}
            {t("instance.adding")}
          {:else if status === "done"}
            <span class="installed-label">{t("instance.added")}</span>
            <span class="remove-label">{t("catalog.remove")}</span>
          {:else if !actions.canChange &&
            !actions.pending &&
            !actions.snapshotError &&
            (kind !== "dataPack" || world)}
            {t("instance.loadingMore")}
          {:else}
            {t("instance.add")}
          {/if}
        </button>
      </CatalogResult>
    {/each}
  </ul>
{/key}

{#if search.hasMore && !search.error}
  {#key search.hits.length}
    <div class="more" {@attach nearEnd(() => void search.more())}>
      {#if search.loading}
        {t("instance.loadingMore")}
      {/if}
    </div>
  {/key}
{/if}

{#if actions.removing}
  {@const hit = actions.removing}
  <ConfirmDialog
    bind:open={actions.confirmingRemove}
    title={t("catalog.removeTitle", { name: hit.title })}
    message={t(`catalog.removeMessage.${kind}`)}
    confirmLabel={t("catalog.remove")}
    onconfirm={() => actions.remove(hit)}
  />
{/if}

{#if shownHit}
  <ProjectDialog
    bind:open={showing}
    {instanceId}
    {kind}
    project={{ source: shownHit.source, id: shownHit.id }}
    fallbackTitle={shownHit.title}
  />
{/if}

{#if actions.preview}
  <InstallPreviewDialog
    preview={actions.preview}
    bind:open={actions.confirming}
    onconfirm={() => void actions.install()}
    oncancel={() => actions.cancelInstall()}
  />
{/if}

<style>
  .search-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }

  .kinds {
    display: flex;
    margin-bottom: 10px;
  }

  .filters {
    display: flex;
    gap: 8px;
    margin-bottom: 12px;
  }

  .filter {
    width: min(220px, calc(50% - 4px));
  }

  .retry-categories {
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    color: var(--accent-fg);
    font-size: 13px;
  }

  .iris {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .iris p {
    flex: 1;
    margin: 0;
  }

  .search {
    flex: 1;
    min-width: 0;
    height: 40px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    color: var(--text);
    font: inherit;
  }

  .search::placeholder {
    color: var(--text-muted);
  }

  .center {
    color: var(--text-muted);
    padding: 32px 0;
    text-align: center;
  }

  .catalog-pending {
    animation: results-in 160ms 120ms var(--ease) backwards;
  }

  .placeholder {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
  }

  .placeholder::before,
  .placeholder span,
  .placeholder span::after {
    content: "";
    border-radius: 12px;
    background: var(--field);
  }

  .placeholder::before {
    width: 54px;
    height: 54px;
  }

  .placeholder span {
    width: min(30%, 14em);
    height: 12px;
    margin-bottom: 24px;
  }

  .placeholder span::after {
    display: block;
    width: 180%;
    height: 9px;
    transform: translateY(24px);
  }

  :global(:root[data-motion="on"]) .populated {
    animation: results-in 210ms var(--ease);
  }

  @keyframes results-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  .populated .add {
    width: 10em;
    padding-inline: 8px;
  }

  .add.done {
    background: var(--field);
    color: var(--text);
    opacity: 1;
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease);
  }

  .add.done:is(:hover, :focus-visible):enabled {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger-text);
  }

  .remove-label,
  .add.done:is(:hover, :focus-visible):enabled .installed-label {
    display: none;
  }

  .add.done:is(:hover, :focus-visible):enabled .remove-label {
    display: inline;
  }

  .more {
    min-height: 32px;
    padding-top: 12px;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }

  .error {
    color: var(--danger-text);
  }

  .manual {
    margin-bottom: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background: var(--field);
    font-size: 13px;
  }

  .manual p {
    margin: 0 0 4px;
  }

  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent-fg);
    font: inherit;
    cursor: pointer;
  }

  .link:hover {
    text-decoration: underline;
  }
</style>
