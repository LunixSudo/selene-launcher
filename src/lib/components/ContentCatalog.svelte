<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { CatalogHit, CatalogSort, ContentKind, Instance } from "#lib/api.ts";
  import { categoryName } from "#lib/categories.ts";
  import { openExternal } from "#lib/external-links.svelte.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { IRIS } from "#lib/state/catalog-actions.svelte.ts";
  import { type CatalogPreviews, CatalogSearch } from "#lib/state/catalog-search.svelte.ts";
  import { catalogs } from "#lib/state/catalog-sessions.svelte.ts";
  import type { InstanceWorlds } from "#lib/state/instance-worlds.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import CatalogInstallStatus from "./CatalogInstallStatus.svelte";
  import CatalogResult from "./CatalogResult.svelte";
  import CatalogResults from "./CatalogResults.svelte";
  import CatalogSearchBar from "./CatalogSearchBar.svelte";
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
    worlds: InstanceWorlds;
    oninstall: () => void;
  } = $props();

  const SORTS: CatalogSort[] = ["relevance", "downloads", "newest", "updated"];

  const instanceId = $derived(instance.id);
  const createdAt = $derived(instance.createdAt);
  const gameVersion = $derived(instance.version);
  const loader = $derived(instance.loader?.loader);
  const loaderVersion = $derived(instance.loader?.version);
  const target = $derived({
    id: instanceId,
    createdAt,
    version: gameVersion,
    loader: loader && loaderVersion !== undefined ? { loader, version: loaderVersion } : null,
  });
  const search = $derived(new CatalogSearch(previews));
  let categoryField: HTMLDivElement;
  let shownHit = $state.raw<CatalogHit | null>(null);
  let showing = $state(false);
  const kind = $derived(kinds.includes(chosenKind) ? chosenKind : (kinds[0] ?? "resourcePack"));
  const kindOptions = $derived(
    kinds.map((value) => ({ value, label: t(`content.kinds.${value}`) })),
  );
  const sortOptions = $derived(
    SORTS.map((value) => ({ value, label: t(`content.sorts.${value}`) })),
  );
  const categoryOptions = $derived(
    search.categories.map((tag) => ({ value: tag.id, label: categoryName(tag.name) })),
  );

  const world = $derived(kind === "dataPack" ? worlds.dataPackFolder : null);
  const actions = $derived.by(() => {
    const profile = target;
    return untrack(() => catalogs.instance(profile, kind, world, search.source, () => oninstall()));
  });
  const canChange = $derived(actions.canChange);
  const irisStatus = $derived(actions.status(IRIS));
  const labels = $derived({
    done: t("catalog.remove"),
    available: actions.reading ? t("instance.loadingMore") : t("instance.add"),
  });
  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));

  $effect(() => search.loadCategories(kind, instanceId));
  $effect(() => search.schedule(target, kind));
  $effect(() => {
    const current = actions;
    const view = kind;
    const source = search.source;
    const folder = world;
    // Loading the world's picker again is not a request to cancel its queue.
    if (view === "dataPack" && current.resumeWorld) {
      if (!worlds.entries) return;
      const saved = current.resumeWorld;
      current.resumeWorld = null;
      if (saved !== folder) {
        worlds.selectDataPack(saved);
        if (worlds.dataPackFolder === saved) return;
      }
    }
    const updating = library.updatingPacks.has(instanceId);
    untrack(() => {
      current.select(view, source, folder);
      showing = false;
      if (!updating) void current.refresh();
    });
  });
  $effect(() => {
    const current = actions;
    return () => {
      catalogs.release(current);
      showing = false;
    };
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
  <div class="kinds reveal">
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

<CatalogSearchBar
  bind:query={search.query}
  bind:source={search.source}
  hint={t("catalog.search")}
/>

<div class="filters reveal">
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
    {#if irisStatus && irisStatus !== "done"}
      <CatalogInstallStatus
        status={irisStatus}
        title="Iris"
        owner={actions.queue.dependencyOf(IRIS)}
      />
    {:else}
      <button
        type="button"
        class="pill-button primary"
        disabled={!canChange || !!irisStatus}
        onclick={() => actions.requestInstall({ ...IRIS, title: "Iris" }, "mod")}
      >
        {t("content.addIris")}
      </button>
    {/if}
  </div>
{/if}

{#if actions.error}
  <p class="error" role="alert">{actions.error}</p>
{/if}

{#if actions.manual.length > 0}
  <div class="manual" role="alert">
    <p>{t("instance.manualDownload")}</p>
    {#each actions.manual as download (download.url)}
      <button type="button" class="link" onclick={() => openExternal(download.url)}>
        {download.title}
      </button>
    {/each}
  </div>
{/if}

<CatalogResults {search}>
  {#snippet row(hit)}
    {const status = $derived(actions.status(hit))}
    <CatalogResult
      {hit}
      downloads={numberFormat.format(hit.downloads)}
      onshow={() => showProject(hit)}
    >
      {#if status && status !== "done"}
        <CatalogInstallStatus {status} title={hit.title} owner={actions.queue.dependencyOf(hit)} />
      {:else}
        {const label = $derived(labels[status ?? "available"])}
        <button
          type="button"
          class={["add", { done: status === "done" }]}
          aria-label={`${label} · ${hit.title}`}
          disabled={status === "done" ? !actions.canRemove : !canChange}
          onclick={() => (status === "done" ? actions.askRemove(hit) : actions.requestInstall(hit))}
        >
          {#if status === "done"}
            <span class="installed-label">{t("instance.added")}</span>
            <span class="remove-label">{label}</span>
          {:else}
            {label}
          {/if}
        </button>
      {/if}
    </CatalogResult>
  {/snippet}
</CatalogResults>

{#if actions.removing}
  {const hit = $derived(actions.removing)}
  <ConfirmDialog
    bind:open={actions.confirmingRemove}
    title={t("catalog.removeTitle", { name: hit.title })}
    message={t("catalog.removeMessage", { file: hit.file.fileName })}
    confirmLabel={t("catalog.remove")}
    onconfirm={() => actions.remove()}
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

{#if !actions.queue.hosted}
  <InstallPreviewDialog queue={actions.queue} />
{/if}

<style>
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

  .filter :global(.field) {
    background: var(--panel-bg);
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

  .add {
    width: 10em;
    padding-inline: 8px;
  }

  .add.done {
    background: var(--field);
    color: var(--text);
    opacity: 1;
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
