<script lang="ts">
  import { api, type ContentKind } from "#lib/api.ts";
  import ContentCatalog from "#lib/components/ContentCatalog.svelte";
  import ContentList from "#lib/components/ContentList.svelte";
  import CrashNotice from "#lib/components/CrashNotice.svelte";
  import GameConsole from "#lib/components/GameConsole.svelte";
  import InstanceSettings from "#lib/components/InstanceSettings.svelte";
  import LaunchButton from "#lib/components/LaunchButton.svelte";
  import LaunchTarget from "#lib/components/LaunchTarget.svelte";
  import ReportDialog from "#lib/components/ReportDialog.svelte";
  import ScreenshotGallery from "#lib/components/ScreenshotGallery.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import ServerList from "#lib/components/ServerList.svelte";
  import ShareDialog from "#lib/components/ShareDialog.svelte";
  import UpdateNotice from "#lib/components/UpdateNotice.svelte";
  import WorldList from "#lib/components/WorldList.svelte";
  import WorldPicker from "#lib/components/WorldPicker.svelte";
  import { playTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { selectionMotion } from "#lib/selection-motion.ts";
  import { CatalogPreviews } from "#lib/state/catalog-search.svelte.ts";
  import { DataPackWorlds } from "#lib/state/data-pack-worlds.svelte.ts";
  import { ContentPreviews, InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { library, loadInstances } from "#lib/state/instances.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { page } from "$app/state";

  type Tab = "content" | "catalog" | "worlds" | "servers" | "screenshots" | "settings" | "logs";

  let chosenTab = $state<Tab | null>(null);
  let refresh = $state(0);
  let chosenKind = $state<ContentKind>("mod");
  let playWorld = $state("");
  let sharing = $state(false);
  let reporting = $state(false);
  let recheck = $state(0);
  let checking = $state(false);

  const instance = $derived(library.instances.find((entry) => entry.id === page.params.id));
  const launch = $derived(instance ? library.launches[instance.id] : undefined);
  const running = $derived(launch?.status === "running");
  const COMMON_TABS: Tab[] = ["worlds", "servers", "screenshots", "settings", "logs"];

  const tabs: Tab[] = ["content", "catalog", ...COMMON_TABS];
  const kinds = $derived<ContentKind[]>(
    instance?.loader
      ? ["mod", "resourcePack", "shaderPack", "dataPack"]
      : ["resourcePack", "dataPack"],
  );
  const kind = $derived(kinds.includes(chosenKind) ? chosenKind : kinds[0]);
  const kindOptions = $derived(
    kinds.map((value) => ({ value, label: t(`content.kinds.${value}`) })),
  );
  const crash = $derived(instance ? library.crashes[instance.id] : undefined);
  const slideTab = selectionMotion();
  const tab = $derived(chosenTab ?? tabs[0]);
  const instanceId = $derived(page.params.id ?? "");
  const worlds = $derived(new DataPackWorlds(instanceId));
  const previews = $derived(new ContentPreviews(instanceId));
  const catalogPreviews = new CatalogPreviews();
  const list = $derived.by(() => {
    if (tab !== "content") return null;
    const world = kind === "dataPack" ? worlds.folder : null;
    if (kind === "dataPack" && !world) return null;
    return new InstalledContent(instanceId, kind, world, previews);
  });

  function contentChanged() {
    previews.clear();
    refresh++;
  }

  function panelFade(node: HTMLElement) {
    if (list) node.scrollTop = 0;
    return scrollFade(node);
  }

  const pickingWorld = $derived(kind === "dataPack" && (tab === "content" || tab === "catalog"));
  $effect(() => {
    if (pickingWorld) return worlds.connect();
  });

  $effect(() => {
    if (!library.loaded) {
      void loadInstances();
    }
  });
</script>

{#if instance}
  <section class="page">
    <header>
      <a class="back-link" href="/">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3L5 8l5 5" /></svg>
        {t("instance.back")}
      </a>
      <div class="heading">
        <h1 class="page-title">{instance.name}</h1>
        <div class="facts">
          <span class="fact">
            <span class="chip">
              {instance.loader ? LOADER_NAMES[instance.loader.loader] : t("instances.vanilla")}
            </span>
            {instance.loader
              ? `${instance.loader.version} · ${instance.version}`
              : instance.version}
          </span>
          {#if instance.playSeconds >= 60}
            <span class="fact">
              {t("instances.playTime", { time: playTime(instance.playSeconds) })}
            </span>
          {/if}
        </div>
      </div>
      <div class="actions">
        <button
          type="button"
          class={["round", { checking }]}
          disabled={checking || !!instance.pack?.installing || !!library.updatingPacks[instance.id]}
          aria-label={t("updates.check")}
          {@attach tooltip(t("updates.check"))}
          onclick={() => recheck++}
        >
          <svg class="spinner" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M19 12a7 7 0 1 1-2.05-4.95M19 4.5V8h-3.5" />
          </svg>
        </button>
        <button
          type="button"
          class="round"
          aria-label={t("instances.openFolder")}
          {@attach tooltip(t("instances.openFolder"))}
          onclick={() => api.openInstanceFolder(instance.id)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
        </button>
        <button
          type="button"
          class="round"
          aria-label={t("instance.share")}
          {@attach tooltip(t("instance.share"))}
          onclick={() => (sharing = true)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.share} /></svg>
        </button>
        <LaunchButton {instance} {launch} variant="detail" world={playWorld} />
        {#if !instance.pack?.installing}
          <LaunchTarget {instance} {running} bind:value={playWorld} />
        {/if}
      </div>
    </header>

    {#if crash}
      <CrashNotice
        {crash}
        onlogs={() => (chosenTab = "logs")}
        onreport={() => (reporting = true)}
        ondismiss={() => delete library.crashes[instance.id]}
      />
    {/if}

    <ReportDialog bind:open={reporting} instanceId={instance.id} />

    <div class="navigation">
      <UpdateNotice
        {instance}
        {list}
        {recheck}
        bind:checking
        disabled={running || library.tasks[instance.id] !== undefined}
        onupdated={contentChanged}
      />

      <div class="tabs" role="tablist">
        {#each tabs as name (name)}
          <button
            type="button"
            role="tab"
            aria-selected={tab === name}
            onclick={() => (chosenTab = name)}
          >
            {t(`instance.${name}`)}
            <span class="tab-mark" aria-hidden="true" {@attach slideTab(tab === name)}></span>
          </button>
        {/each}
      </div>
    </div>

    {#key tab}
      <div
        class={["content", { files: tab === "worlds" || tab === "screenshots" }]}
        role="tabpanel"
        {@attach panelFade}
      >
        {#if tab === "content"}
          <div class="kit">
            <div class="kinds">
              <Segmented
                bind:value={() => kind, (value) => (chosenKind = value)}
                options={kindOptions}
                name="content-kind"
                label={t("instance.content")}
              />
            </div>
            {#if kind === "dataPack"}
              <WorldPicker {worlds} />
            {/if}
            {#if list}
              {#key list}
                <ContentList {list} {refresh} />
              {/key}
            {/if}
            <button
              type="button"
              class="pill-button primary add"
              onclick={() => (chosenTab = "catalog")}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
              {t("instance.add")}
            </button>
          </div>
        {:else if tab === "catalog"}
          <ContentCatalog
            {instance}
            previews={catalogPreviews}
            {kinds}
            bind:kind={chosenKind}
            {worlds}
            oninstall={contentChanged}
          />
        {:else if tab === "worlds"}
          <WorldList instanceId={instance.id} />
        {:else if tab === "servers"}
          <ServerList instanceId={instance.id} />
        {:else if tab === "screenshots"}
          <ScreenshotGallery instanceId={instance.id} />
        {:else if tab === "logs"}
          <GameConsole instanceId={instance.id} />
        {:else}
          {#if !instance.loader}
            <p class="muted">{t("instance.noLoader")}</p>
          {/if}
          {#key instance.id}
            <InstanceSettings {instance} />
          {/key}
        {/if}
      </div>
    {/key}
  </section>

  <ShareDialog {instance} bind:open={sharing} />
{/if}

<style>
  .page {
    container: instance / inline-size;
    --instance-gap: 16px;
    gap: var(--instance-gap);
  }

  /* In a narrow window the buttons move under the name instead of squeezing it. */
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 6px 20px;
    padding-top: 4px;
  }

  .back-link {
    flex-basis: 100%;
  }

  .heading {
    flex: 1 1 220px;
    min-width: 0;
  }

  h1 {
    overflow: hidden;
    font-size: clamp(29px, 3.25cqi, 38px);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 9px;
  }

  @media (max-height: 660px) {
    .page {
      --instance-gap: 10px;
    }

    .facts {
      margin-top: 5px;
    }
  }

  .fact {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 26px;
    color: var(--text-2);
    font-size: 13.5px;
    font-weight: 750;
    overflow-wrap: anywhere;
  }

  .fact + .fact::before {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-muted);
    content: "";
  }

  .chip {
    padding: 3px 10px;
    border-radius: 7px;
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-size: 11.5px;
    font-weight: 800;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    max-width: 100%;
    margin-left: auto;
    --target-height: 46px;
    --target-width: 200px;
    --target-fill: var(--panel-bg);
    white-space: nowrap;
  }

  .actions svg {
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .round {
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text-2);
    backdrop-filter: var(--glass);
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease),
      transform 260ms var(--spring);
  }

  .round:hover:enabled {
    background: var(--surface-hover);
    color: var(--text);
  }

  .round:active:enabled {
    transform: scale(0.94);
  }

  .round.checking svg {
    animation: spin 0.9s linear infinite var(--loop-state);
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .navigation {
    flex: none;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0 clamp(12px, 2cqi, 28px);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    position: relative;
    min-height: 39px;
    padding: 0 0 6px;
    border: none;
    background: transparent;
    color: var(--text-2);
    font-size: 14.5px;
    font-weight: 750;
    transition: color 150ms var(--ease);
  }

  .tabs button:hover,
  .tabs button[aria-selected="true"] {
    color: var(--text);
  }

  .tab-mark {
    visibility: hidden;
    pointer-events: none;
    transform-origin: left center;
    position: absolute;
    inset: auto 0 -1px;
    height: 3px;
    border-radius: 3px;
    background: var(--accent);
  }

  .tabs button[aria-selected="true"] .tab-mark {
    visibility: visible;
  }

  @container instance (width < 840px) {
    .actions {
      justify-content: flex-start;
      gap: 8px;
      margin: 4px auto 0 0;
      --target-width: 188px;
    }

    .heading {
      flex-basis: 100%;
    }

    .tabs button {
      min-height: 34px;
      font-size: 13px;
    }
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: 8px;
  }

  .files :global(.notice) {
    width: fit-content;
    margin: 0 auto 0 0;
    padding: 8px 14px;
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .files > :global(.notice) {
    margin-bottom: 12px;
  }

  .files :global(.notice.error) {
    color: var(--danger-text);
  }

  .files :global(.empty-state) {
    padding: 40px 20px;
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
  }

  .files :global(.empty-state p),
  .files :global(.icon-button) {
    color: var(--text-2);
  }

  .files :global(.icon-button svg) {
    width: 18px;
    height: 18px;
  }

  /* The kinds, the list's own buttons and Add share one line above the list. */
  .kit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 10px;
  }

  .kit > :global(*) {
    flex: 1 1 100%;
    order: 3;
  }

  .kit > .kinds {
    display: flex;
    flex: none;
    order: 0;
    margin-bottom: 12px;
  }

  .kit > :global(.toolbar) {
    flex: 1 0 auto;
    order: 1;
  }

  .kit > .add {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    order: 2;
    height: 38px;
    margin-bottom: 12px;
  }

  @container instance (width < 760px) {
    .kit > .kinds {
      flex-basis: 100%;
    }

    .kit > .kinds :global(.segmented) {
      flex: 1;
    }

    .kit > .kinds :global(label) {
      flex: 1;
      padding-inline: 8px;
    }
  }

  .kit > .add svg {
    width: 17px;
    height: 17px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }

  .muted {
    color: var(--text-muted);
  }
</style>
