<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { CatalogHit, CatalogSort, ContentKind, Source } from "#lib/api.ts";
  import { categoryName } from "#lib/categories.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { nearEnd } from "#lib/near-end.ts";
  import { CatalogActions, IRIS } from "#lib/state/catalog-actions.svelte.ts";
  import { CatalogSearch, projectKey } from "#lib/state/catalog-search.svelte.ts";
  import type { DataPackWorlds } from "#lib/state/data-pack-worlds.svelte.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import InstallPreviewDialog from "./InstallPreviewDialog.svelte";
  import ProjectDialog from "./ProjectDialog.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import WorldPicker from "./WorldPicker.svelte";

  let {
    instanceId,
    kinds,
    kind: chosenKind = $bindable("mod"),
    worlds,
    oninstall,
  }: {
    instanceId: string;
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

  const search = new CatalogSearch();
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
  $effect(() => search.schedule(instanceId, kind));
  $effect(() => {
    const current = actions;
    void current.refresh();
    return () => current.dispose();
  });

  function showProject(hit: CatalogHit) {
    shownHit = hit;
    showing = true;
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
  <div class="filter">
    <Select
      multiple
      bind:value={search.selected}
      options={categoryOptions}
      placeholder={t("content.allCategories")}
    />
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
      class="add"
      disabled={!actions.canChange}
      onclick={() => actions.requestInstall(IRIS, "mod")}
    >
      {t("content.addIris")}
    </button>
  </div>
{/if}

{#if error}
  <p class="error" role="alert">{error}</p>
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
  <p class="muted center">{t("instance.nothingFound")}</p>
{/if}

<ul>
  {#each search.hits as hit (projectKey(hit))}
    {@const status = actions.status(hit)}
    <li>
      {#if hit.iconUrl}
        <img src={hit.iconUrl} alt="" loading="lazy">
      {:else}
        <span class="icon-placeholder" aria-hidden="true"></span>
      {/if}
      <div class="info">
        <span class="title">
          <button type="button" class="link name" onclick={() => showProject(hit)}>
            {hit.title}
          </button>
          <span class="muted">· {hit.author}</span>
        </span>
        <span class="description">{hit.description}</span>
        <span class="muted">
          {t("instance.downloads", { count: numberFormat.format(hit.downloads) })}
          ·
          <button type="button" class="link source" onclick={() => openUrl(hit.pageUrl)}>
            {t("instance.openPage")}
          </button>
        </span>
      </div>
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
    </li>
  {/each}
</ul>

{#if search.hasMore}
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
    width: 220px;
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

  .link.name {
    color: var(--text);
    font-weight: 600;
  }

  .link.name:hover {
    color: var(--accent);
    text-decoration: none;
  }

  .search {
    flex: 1;
    min-width: 0;
    height: 38px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  ul {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface);
  }

  img,
  .icon-placeholder {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 12px;
    background: var(--field);
  }

  .info {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  .title {
    font-weight: 600;
  }

  .description {
    display: -webkit-box;
    overflow: hidden;
    font-size: 13px;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .muted {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 400;
  }

  .center {
    padding: 32px 0;
    text-align: center;
  }

  .add {
    flex: none;
    min-width: 96px;
    height: 32px;
    padding: 0 14px;
    border: none;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .add:disabled {
    opacity: 0.7;
  }

  .add.done {
    background: var(--field);
    color: var(--text);
    opacity: 1;
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease);
  }

  .add.done:hover {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
  }

  .remove-label,
  .add.done:hover .installed-label {
    display: none;
  }

  .add.done:hover .remove-label {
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
    color: var(--danger);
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
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }

  .link:hover {
    text-decoration: underline;
  }

  .source {
    font-size: 12px;
  }
</style>
