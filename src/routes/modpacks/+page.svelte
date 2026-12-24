<script lang="ts">
  import { onMount } from "svelte";
  import type { CatalogHit, CatalogSort, Instance } from "#lib/api.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import CatalogResult from "#lib/components/CatalogResult.svelte";
  import CatalogResults from "#lib/components/CatalogResults.svelte";
  import CatalogSource from "#lib/components/CatalogSource.svelte";
  import ImportStatus from "#lib/components/ImportStatus.svelte";
  import ModpackDialog from "#lib/components/ModpackDialog.svelte";
  import PackDownloads from "#lib/components/PackDownloads.svelte";
  import Select from "#lib/components/Select.svelte";
  import { instanceHref } from "#lib/history.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { projectKey } from "#lib/state/catalog-search.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { installedPacks, Modpacks } from "#lib/state/modpacks.svelte.ts";
  import { goto, snapshot } from "$app/navigation";
  import { navigating } from "$app/state";

  const search = new Modpacks();
  snapshot({
    id: "modpacks",
    capture: () => search.capture(),
    restore: (view) => search.restore(view),
  });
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
  const returning = $derived(navigating.type === "popstate");
  $effect(() => (returning ? undefined : search.schedule()));
  $effect(() => search.checkInstalled(library.instances));

  function choose(hit: CatalogHit, instances: Instance[]) {
    chosen = { hit, instances };
    dialogOpen = true;
  }

  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));
</script>

<section class="page catalog">
  <header class="reveal">
    <BackLink />
    <div class="heading">
      <h1 class="page-title">{t("modpacks.title")}</h1>
      <PackDownloads />
    </div>
  </header>

  <div class="filters reveal">
    <input
      class="search"
      type="search"
      data-search
      bind:value={search.query}
      placeholder={t("modpacks.search")}
      aria-label={t("modpacks.search")}
    >
    <CatalogSource bind:value={search.source} name="modpack-source" />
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
  <ImportStatus />

  <div class="scroll" {@attach scrollFade}>
    <CatalogResults {search}>
      {#snippet row(hit)}
        {const key = $derived(projectKey(hit))}
        {const instances = $derived(installedPacks(hit, library.instances))}
        {const single = $derived(instances.length === 1 ? instances[0] : undefined)}
        {const pending = $derived(instances.find((item) => item.pack?.installing))}
        {#snippet action(
          label: string,
          onclick?: () => void,
          variant?: "ghost" | "done",
          title?: string,
        )}
          <button
            type="button"
            class={["install", variant]}
            aria-label={`${label} · ${hit.title}`}
            disabled={!onclick}
            {title}
            {onclick}
          >
            {label}
          </button>
        {/snippet}
        <CatalogResult {hit} downloads={numberFormat.format(hit.downloads)}>
          {#if library.imports.pending.has(key)}
            {@render action(t("modpacks.installing"))}
          {:else if pending}
            {@render action(t("updates.resumePack"), () => goto(instanceHref(pending.id)))}
          {:else if instances.length > 0}
            {@render action(
              single
                ? t("modpacks.installed")
                : t("modpacks.installedCount", { count: instances.length }),
              () => goto(single ? instanceHref(single.id) : "/"),
              "done",
              instances.map((instance) => instance.name).join(", "),
            )}
            {#if search.checkErrors[key]}
              {@render action(
                t("account.retry"),
                () => search.check(hit, true),
                "ghost",
                search.checkErrors[key],
              )}
            {:else if instances.length > 1 ||
              (single && search.latest[key] && search.latest[key] !== single.pack?.versionId)}
              {@render action(t("modpacks.update"), () => choose(hit, instances), "ghost")}
            {/if}
            {@render action(t("modpacks.add"), () => choose(hit, []), "ghost")}
          {:else}
            {@render action(t("modpacks.install"), () => choose(hit, []))}
          {/if}
        </CatalogResult>
      {/snippet}
    </CatalogResults>
  </div>
</section>

{#if chosen}
  {const hit = $derived(chosen.hit)}
  <ModpackDialog
    bind:open={dialogOpen}
    source={hit.source}
    projectId={hit.id}
    title={hit.title}
    instances={chosen.instances}
    gameVersion={search.gameVersion}
  />
{/if}

<style>
  .page {
    container: packs / inline-size;
  }

  .heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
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

  .install.done,
  .install.ghost {
    background: var(--field);
    color: var(--text);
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
