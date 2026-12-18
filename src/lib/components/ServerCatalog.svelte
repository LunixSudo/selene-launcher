<script lang="ts">
  import { fly } from "svelte/transition";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { engines, type LocalServer, supportsPlugins } from "#lib/local-servers.ts";
  import { projectKey } from "#lib/state/catalog-search.svelte.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import type { ServerForm } from "#lib/state/servers-form.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import CatalogPagination from "./CatalogPagination.svelte";
  import CatalogPending from "./CatalogPending.svelte";
  import CatalogResult from "./CatalogResult.svelte";
  import CatalogSearchBar from "./CatalogSearchBar.svelte";
  import Segmented from "./Segmented.svelte";
  import ServerAddonActions from "./ServerAddonActions.svelte";

  let {
    server,
    details,
    form,
    busy,
  }: { server: LocalServer; details: ServerDetails; form: ServerForm; busy: boolean } = $props();

  const targets: { value: "paper" | "fabric"; label: string }[] = [
    { value: "paper", label: engines.paper },
    { value: "fabric", label: engines.fabric },
  ];
  const catalog = $derived(details.catalog);
  const vanilla = $derived(server.engine === "vanilla");
  const locked = $derived(busy || details.running || !!details.listError);
  const plugins = $derived(supportsPlugins(vanilla ? catalog.preview : server.engine));
  const hint = $derived(s(plugins ? "findPlugin" : "findMod"));
  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));

  $effect(() => catalog.schedule(server.id, vanilla));
</script>

{#if vanilla}
  <div class="preview">
    <Segmented
      name="preview-engine"
      options={targets}
      label={s("engine")}
      bind:value={catalog.preview}
    />
    <button
      type="button"
      class="pill-button primary"
      disabled={busy || details.running}
      onclick={() => form.change(server, catalog.preview)}
    >
      {s("changeEngine")} · {engines[catalog.preview]}
    </button>
  </div>
{/if}
<CatalogSearchBar bind:query={catalog.query} bind:source={catalog.source} {hint} maxlength={160} />
{#if vanilla || details.running}
  <p class="notice">{s(vanilla ? "vanillaHint" : "stopToInstall")}</p>
{:else if details.listError || details.checkError}
  <div class="notice" role="alert">
    <span class="error">{details.listError || `${s("checkFailed")} · ${details.checkError}`}</span>
    <button type="button" class="pill-button" onclick={() => details.refreshAddons()}>
      {t("account.retry")}
    </button>
  </div>
{/if}

{#key catalog.hits[0]}
  {#if catalog.hits.length}
    <ul
      class="catalog-results"
      aria-busy={catalog.loading}
      in:fly={{ y: 3, opacity: 0.3, duration: motionEnabled() ? 170 : 0 }}
    >
      {#each catalog.hits as hit (projectKey(hit))}
        {@const key = projectKey(hit)}
        {@const files = details.installed.get(key)}
        <CatalogResult {hit} downloads={numberFormat.format(hit.downloads)}>
          {#if !vanilla && files}
            {#each files as file (file)}
              {@const title = files.length > 1 ? file.name : hit.title}
              {@const version = details.byHash.get(file.sha1)?.version}
              <div class="managed">
                <span title={file.name}>
                  {files.length > 1
                    ? file.name
                    : file.enabled
                      ? t("instance.added")
                      : s("disabled")}
                  {#if version && files.length === 1}
                    · {version}
                  {/if}
                </span>
                <ServerAddonActions {details} {file} {title} {locked} />
              </div>
            {/each}
          {:else if !vanilla}
            <button
              type="button"
              class="pill-button add primary"
              disabled={locked || details.checking}
              onclick={() => details.installAddon(hit)}
            >
              {catalog.installing === key ? t("instance.adding") : t("project.install")}
            </button>
          {/if}
        </CatalogResult>
      {/each}
    </ul>
  {/if}
  {#if catalog.error}
    <div class="status">
      <p role="alert" class="error">{catalog.error}</p>
      <button type="button" class="pill-button" onclick={() => catalog.retry()}>
        {t("account.retry")}
      </button>
    </div>
  {:else if catalog.loading && !catalog.hits.length}
    <CatalogPending />
  {:else if !catalog.hits.length}
    <p class="status" role="status">{t("instance.nothingFound")}</p>
  {:else if details.tab === "catalog"}
    <CatalogPagination search={catalog} />
  {/if}
{/key}

<style>
  .preview,
  .notice {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 10px;
  }

  p {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .add {
    width: 10em;
    padding-inline: 8px;
  }

  .status {
    display: grid;
    justify-items: center;
    gap: 12px;
    padding: 32px 16px;
    text-align: center;
  }

  .error {
    color: var(--danger-text);
  }

  .managed {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    min-width: 0;
    gap: 4px 10px;
  }
  .managed span {
    flex-basis: 100%;
    font-size: 12px;
    color: var(--text-2);
    text-align: end;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
