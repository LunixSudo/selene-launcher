<script lang="ts">
  import { onMount } from "svelte";
  import type { CatalogHit, CatalogSort, Instance, Source } from "#lib/api.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import CatalogResult from "#lib/components/CatalogResult.svelte";
  import ModpackDialog from "#lib/components/ModpackDialog.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import Select from "#lib/components/Select.svelte";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { nearEnd } from "#lib/near-end.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { projectKey } from "#lib/state/catalog-search.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { installedPacks, Modpacks } from "#lib/state/modpacks.svelte.ts";
  import { goto } from "$app/navigation";

  const search = new Modpacks();
  const SOURCES: { value: Source; label: string }[] = [
    { value: "modrinth", label: "Modrinth" },
    { value: "curseforge", label: "CurseForge" },
  ];
  const SORTS: CatalogSort[] = ["relevance", "downloads", "newest", "updated"];

  let dialogOpen = $state(false);
  let chosen = $state.raw<{ hit: CatalogHit; instances: Instance[] } | null>(null);

  const sortOptions = $derived(
    SORTS.map((value) => ({ value, label: t(`content.sorts.${value}`) })),
  );
  const versionOptions = $derived([
    { value: "", label: t("modpacks.anyVersion") },
    ...search.releases.map((value) => ({ value, label: value })),
  ]);

  onMount(() => {
    void search.loadReleases();
  });
  $effect(() => search.schedule());
  $effect(() => search.checkInstalled(library.instances));

  function choose(hit: CatalogHit, instances: Instance[]) {
    chosen = { hit, instances };
    dialogOpen = true;
  }

  function trackInstall(hit: CatalogHit, done: Promise<Instance | null>) {
    return search.trackInstall(hit, done, () =>
      library.importError ? t(`errors.${library.importError.kind}`) : "",
    );
  }

  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));
</script>

<section class="page">
  <header>
    <BackLink />
    <h1 class="page-title">{t("modpacks.title")}</h1>
  </header>

  <div class="filters">
    <input
      class="search"
      type="search"
      data-search
      bind:value={search.query}
      placeholder={t("modpacks.search")}
      aria-label={t("modpacks.search")}
    >
    <Segmented
      bind:value={search.source}
      options={SOURCES}
      name="modpack-source"
      label={t("instance.source")}
    />
    <div class="select">
      <Select bind:value={search.gameVersion} options={versionOptions} />
    </div>
    <div class="select">
      <Select bind:value={search.sort} options={sortOptions} />
    </div>
  </div>

  {#if search.releasesError}
    <div class="error" role="alert">
      <span>{t("welcome.version")} · {search.releasesError}</span>
      <button type="button" class="pill-button" onclick={() => search.loadReleases()}>
        {t("account.retry")}
      </button>
    </div>
  {/if}
  {#if search.installError}
    <p class="error" role="alert">{search.installError}</p>
  {/if}

  <div class="scroll" {@attach scrollFade}>
    {#if search.loading && !search.hits.length}
      <p class="center" role="status">{t("instance.loadingMore")}</p>
    {:else if !search.hits.length && !search.error}
      <p class="center">{t("instance.nothingFound")}</p>
    {/if}

    <ul class="catalog-results">
      {#each search.hits as hit (projectKey(hit))}
        {@const key = projectKey(hit)}
        {@const instances = installedPacks(hit, library.instances)}
        {@const pending = instances.find((item) => item.pack?.installing)}
        <CatalogResult {hit} downloads={numberFormat.format(hit.downloads)}>
          {#if search.installing[key]}
            <button type="button" class="install" disabled>{t("modpacks.installing")}</button>
          {:else if pending}
            <button type="button" class="install" onclick={() => goto(`/instance/${pending.id}`)}>
              {t("updates.resumePack")}
            </button>
          {:else if instances.length > 0}
            <button
              type="button"
              class="install done"
              title={instances.map((instance) => instance.name).join(", ")}
              onclick={() =>
                instances.length === 1 ? goto(`/instance/${instances[0].id}`) : goto("/")}
            >
              {instances.length === 1
                ? t("modpacks.installed")
                : t("modpacks.installedCount", { count: instances.length })}
            </button>
            {#if search.checkErrors[key]}
              <button
                type="button"
                class="install ghost"
                title={search.checkErrors[key]}
                onclick={() => search.check(hit, true)}
              >
                {t("account.retry")}
              </button>
            {:else if instances.length > 1 ||
              (search.latest[key] && search.latest[key] !== instances[0].pack?.versionId)}
              <button type="button" class="install ghost" onclick={() => choose(hit, instances)}>
                {t("modpacks.update")}
              </button>
            {/if}
            <button type="button" class="install ghost" onclick={() => choose(hit, [])}>
              {t("modpacks.add")}
            </button>
          {:else}
            <button type="button" class="install" onclick={() => choose(hit, [])}>
              {t("modpacks.install")}
            </button>
          {/if}
        </CatalogResult>
      {/each}
    </ul>

    {#if search.error}
      <div class="error" role="alert">
        <span>{search.error}</span>
        <button type="button" class="pill-button" onclick={() => search.retry()}>
          {t("account.retry")}
        </button>
      </div>
    {:else if search.hasMore}
      {#key search.hits.length}
        <div class="more" {@attach nearEnd(() => void search.more())}>
          {#if search.loading}
            {t("instance.loadingMore")}
          {/if}
        </div>
      {/key}
    {/if}
  </div>
</section>

{#if chosen}
  {@const hit = chosen.hit}
  <ModpackDialog
    bind:open={dialogOpen}
    source={hit.source}
    projectId={hit.id}
    title={hit.title}
    instances={chosen.instances}
    gameVersion={search.gameVersion}
    oninstall={(done) => trackInstall(hit, done)}
  />
{/if}

<style>
  .page {
    container: packs / inline-size;
  }

  header {
    display: grid;
    gap: 4px;
    padding-top: 8px;
  }

  .filters {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(160px, 17%) minmax(232px, 22%);
    align-items: center;
    gap: 8px;
  }

  .search {
    min-width: 0;
    height: 40px;
    padding: 0 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    color: var(--text);
    font: inherit;
  }

  .search::placeholder {
    color: var(--text-muted);
  }

  .select :global(.field) {
    gap: 6px;
    height: 40px;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
  }

  @container packs (width < 790px) {
    .filters {
      grid-template-columns: 1fr 1fr;
    }

    .filters :global(.segmented label) {
      flex: 1;
    }
  }

  .scroll {
    flex: 1;
    min-height: 0;
    margin: 0 -18px -24px;
    overflow-y: auto;
    padding: 0 18px 24px;
  }

  .center {
    padding: 32px 0;
    text-align: center;
    color: var(--text-muted);
  }

  .install.done,
  .install.ghost {
    background: var(--field);
    color: var(--text);
  }

  .more {
    min-height: 32px;
    padding-top: 12px;
    color: var(--text-muted);
    font-size: 13px;
    text-align: center;
  }

  .error {
    margin: 0;
    display: flex;
    gap: 12px;
    align-items: center;
    overflow-wrap: anywhere;
    color: var(--danger-text);
  }

  .error .pill-button {
    color: var(--text);
  }
</style>
