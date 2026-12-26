<script lang="ts">
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { engines, type LocalServer, supportsPlugins } from "#lib/local-servers.ts";
  import { projectKey } from "#lib/state/catalog-search.svelte.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import type { ServerForm } from "#lib/state/servers-form.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import CatalogInstallStatus from "./CatalogInstallStatus.svelte";
  import CatalogResult from "./CatalogResult.svelte";
  import CatalogResults from "./CatalogResults.svelte";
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
  const serverId = $derived(server.id);
  const engine = $derived(server.engine);
  const version = $derived(server.version);
  const vanilla = $derived(engine === "vanilla");
  const locked = $derived(busy || details.running || !!details.listError);
  const plugins = $derived(supportsPlugins(vanilla ? catalog.preview : engine));
  const hint = $derived(s(plugins ? "findPlugin" : "findMod"));
  const numberFormat = $derived(new Intl.NumberFormat(locale(), { notation: "compact" }));

  $effect(() => catalog.schedule(serverId, engine, version));
</script>

{#if vanilla}
  <div class="preview reveal">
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
  <p class="notice reveal">{s(vanilla ? "vanillaHint" : "stopToInstall")}</p>
{:else if details.listError || details.checkError}
  <div class="notice" role="alert">
    <span class="error">{details.listError || `${s("checkFailed")} · ${details.checkError}`}</span>
    <button
      type="button"
      class="pill-button"
      disabled={busy || details.checking}
      onclick={() => details.refreshAddons()}
    >
      {t("account.retry")}
    </button>
  </div>
{/if}

<CatalogResults search={catalog} active={details.tab === "catalog"}>
  {#snippet row(hit)}
    {const key = $derived(projectKey(hit))}
    {const files = $derived(details.installed.get(key))}
    <CatalogResult {hit} downloads={numberFormat.format(hit.downloads)}>
      {#if !vanilla && files}
        {#each files as file (file)}
          {const title = $derived(files.length > 1 ? file.name : hit.title)}
          {const version = $derived(details.byHash.get(file.sha1)?.version)}
          <div class="managed">
            <span {@attach files.length > 1 ? overflowTooltip(file.name) : tooltip(file.name)}>
              {files.length > 1 ? file.name : file.enabled ? t("instance.added") : s("disabled")}
              {#if version && files.length === 1}
                · {version}
              {/if}
            </span>
            <ServerAddonActions {details} {file} {title} {locked} />
          </div>
        {/each}
      {:else if !vanilla}
        {const status = $derived(details.installs.status(hit))}
        {#if status}
          <CatalogInstallStatus
            {status}
            title={hit.title}
            owner={details.installs.dependencyOf(hit)}
          />
        {:else}
          <button
            type="button"
            class="add"
            aria-label={`${t("project.install")} · ${hit.title}`}
            disabled={!details.canQueueAddon || (busy && !details.installs.active)}
            onclick={() => details.installAddon(hit)}
          >
            {t("project.install")}
          </button>
        {/if}
      {/if}
    </CatalogResult>
  {/snippet}
</CatalogResults>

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
