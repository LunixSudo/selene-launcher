<script lang="ts">
  import { api, type ContentKind } from "#lib/api.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import ContentCatalog from "#lib/components/ContentCatalog.svelte";
  import ContentList from "#lib/components/ContentList.svelte";
  import CrashNotice from "#lib/components/CrashNotice.svelte";
  import DetailHeader from "#lib/components/DetailHeader.svelte";
  import DetailTabs from "#lib/components/DetailTabs.svelte";
  import GameConsole from "#lib/components/GameConsole.svelte";
  import GameTransfer from "#lib/components/GameTransfer.svelte";
  import InstanceSettings from "#lib/components/InstanceSettings.svelte";
  import LaunchButton from "#lib/components/LaunchButton.svelte";
  import LaunchTarget from "#lib/components/LaunchTarget.svelte";
  import LibraryStatus from "#lib/components/LibraryStatus.svelte";
  import PackDownloads from "#lib/components/PackDownloads.svelte";
  import ReportDialog from "#lib/components/ReportDialog.svelte";
  import ScreenshotGallery from "#lib/components/ScreenshotGallery.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import ServerList from "#lib/components/ServerList.svelte";
  import ShareDialog from "#lib/components/ShareDialog.svelte";
  import UpdateNotice from "#lib/components/UpdateNotice.svelte";
  import WorldList from "#lib/components/WorldList.svelte";
  import WorldPicker from "#lib/components/WorldPicker.svelte";
  import { describeError } from "#lib/errors.ts";
  import { playTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { withErrorToast } from "#lib/notify.ts";
  import { canExportPack } from "#lib/pack-file.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { CatalogPreviews } from "#lib/state/catalog-search.svelte.ts";
  import { ContentPreviews, InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { InstanceWorlds } from "#lib/state/instance-worlds.svelte.ts";
  import { activity, filesBusy, library, loadInstances } from "#lib/state/instances.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { snapshot } from "$app/navigation";
  import type { PageProps } from "./$types";

  type Tab = "content" | "catalog" | "worlds" | "servers" | "screenshots" | "settings" | "logs";

  let chosenTab = $state<Tab | null>(null);
  let refresh = $state(0);
  let chosenKind = $state<ContentKind>("mod");
  let sharing = $state(false);
  let reporting = $state(false);
  let recheck = $state(0);
  let checking = $state(false);

  let { params }: PageProps = $props();
  const instanceId = $derived(params.id);
  const instance = $derived(library.byId.get(instanceId));
  const launch = $derived(instance ? library.launches.get(instance.id) : undefined);
  const running = $derived(launch?.status === "running");
  const busy = $derived(launch?.status === "preparing" ? activity(instanceId) : null);
  const packBusy = $derived(!!instance?.pack?.installing || library.updatingPacks.has(instanceId));
  const tabs: Tab[] = [
    "content",
    "catalog",
    "worlds",
    "servers",
    "screenshots",
    "settings",
    "logs",
  ];
  const kinds = $derived<[ContentKind, ...ContentKind[]]>(
    instance?.loader
      ? ["mod", "resourcePack", "shaderPack", "dataPack"]
      : ["resourcePack", "dataPack"],
  );
  const kind = $derived(kinds.includes(chosenKind) ? chosenKind : kinds[0]);
  const kindOptions = $derived(
    kinds.map((value) => ({ value, label: t(`content.kinds.${value}`) })),
  );
  const crash = $derived(instance ? library.crashes.get(instance.id) : undefined);
  const panelId = $props.id();
  const tabOptions = $derived(tabs.map((id) => ({ id, label: t(`instance.${id}`) })));
  const tab = $derived(chosenTab ?? "content");
  const worlds = $derived(new InstanceWorlds(instanceId));
  const previews = $derived(new ContentPreviews(instanceId));
  let catalogPreviews = $state.raw(new CatalogPreviews());
  let positions = $state.raw<Partial<Record<Tab | ContentKind, { top: number }>>>({});
  let filters = $state<Partial<Record<ContentKind, string>>>({});
  snapshot({
    id: "instance-detail",
    capture: () => ({
      id: instanceId,
      createdAt: instance?.createdAt,
      tab,
      kind,
      catalog: catalogPreviews.filters,
      filters: { ...filters },
      positions,
    }),
    restore: (view) => {
      if (!instance || instance.id !== view.id || instance.createdAt !== view.createdAt) return;
      catalogPreviews = new CatalogPreviews();
      catalogPreviews.filters = view.catalog;
      positions = view.positions;
      filters = view.filters;
      chosenKind = view.kind;
      chosenTab = view.tab;
    },
    reset: () => {
      chosenKind = "mod";
      chosenTab = null;
      positions = {};
      filters = {};
      catalogPreviews = new CatalogPreviews();
    },
  });
  const list = $derived.by(() => {
    if (tab !== "content") return null;
    const world = kind === "dataPack" ? worlds.dataPackFolder : null;
    if (kind === "dataPack" && !world) return null;
    return new InstalledContent(instanceId, kind, world, previews);
  });

  function contentChanged() {
    previews.clear();
    refresh++;
  }

  function panelFade(node: HTMLElement) {
    if (tab === "catalog" || tab === "logs") return scrollFade(node);
    const key = tab === "content" ? kind : tab;
    positions[key] ??= { top: 0 };
    return scrollFade(node, positions[key]);
  }

  const pickingWorld = $derived(kind === "dataPack" && (tab === "content" || tab === "catalog"));
  $effect(() => (pickingWorld ? worlds.connect() : undefined));

  $effect(() => {
    if (!library.loaded) {
      void loadInstances();
    }
  });
</script>

{#if instance}
  <section class="page">
    <DetailHeader
      href="/"
      back={t("instance.back")}
      itemId={instance.id}
      name={instance.name}
      cover={instance.cover}
      icon={instance.icon}
      engine={instance.loader ? LOADER_NAMES[instance.loader.loader] : t("instances.vanilla")}
      version={instance.loader
        ? `${instance.loader.version} · ${instance.version}`
        : instance.version}
    >
      {#snippet facts()}
        {#if busy?.background}
          <GameTransfer {busy} compact />
        {:else if instance.playSeconds >= 60}
          {t("instances.playTime", { time: playTime(instance.playSeconds) })}
        {/if}
      {/snippet}
      <PackDownloads instanceId={instance.id} />
      <button
        type="button"
        class={["round", { checking }]}
        disabled={checking || packBusy}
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
        onclick={() =>
          withErrorToast(t("instances.openFolder"), () => api.openInstanceFolder(instance.id))}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
      </button>
      {#if canExportPack(instance.loader)}
        <button
          type="button"
          class="round"
          disabled={filesBusy(instanceId)}
          aria-haspopup="dialog"
          aria-label={t("instance.share")}
          {@attach tooltip(t("instance.share"))}
          onclick={() => (sharing = true)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.share} /></svg>
        </button>
      {/if}
      <LaunchButton
        {instance}
        {launch}
        variant="detail"
        world={worlds.playFolder}
        describedBy={launch?.status === "failed" ? `${panelId}-launch-error` : undefined}
      />
      {#if !instance.pack?.installing}
        <LaunchTarget {instance} {running} {worlds} />
      {/if}
    </DetailHeader>

    {#if launch?.status === "failed"}
      <div class="launch-error">
        <p id="{panelId}-launch-error" role="alert">{describeError(launch.error)}</p>
        <button
          class="icon-button"
          type="button"
          aria-label={t("account.dismiss")}
          {@attach tooltip(t("account.dismiss"))}
          onclick={() => library.launches.delete(instance.id)}
        >
          <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5 5l10 10M5 15 15 5" /></svg>
        </button>
      </div>
    {:else if crash}
      <CrashNotice
        {crash}
        onlogs={() => (chosenTab = "logs")}
        onreport={() => (reporting = true)}
        ondismiss={() => library.crashes.delete(instance.id)}
      />
    {/if}

    <ReportDialog bind:open={reporting} instanceId={instance.id} />

    <div class="navigation">
      <UpdateNotice
        {instance}
        {list}
        {recheck}
        bind:checking
        disabled={filesBusy(instance.id)}
        onupdated={contentChanged}
      />

      <DetailTabs
        tabs={tabOptions}
        value={tab}
        label={instance.name}
        {panelId}
        onselect={(id) => (chosenTab = id)}
      />
    </div>

    {#key `${instanceId}:${tab}`}
      <div
        class={[
          "content reveal-panel",
          { catalog: tab === "catalog", files: tab === "worlds" || tab === "screenshots" },
        ]}
        id={panelId}
        role="tabpanel"
        aria-labelledby={`${panelId}-${tab}`}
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
                <ContentList
                  {list}
                  {refresh}
                  bind:query={() => filters[kind] ?? "", (value) => (filters[kind] = value)}
                />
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
          <WorldList {worlds} />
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
          {#key JSON.stringify([instance.id, instance.createdAt])}
            <InstanceSettings {instance} />
          {/key}
        {/if}
      </div>
    {/key}
  </section>

  <ShareDialog {instance} bind:open={sharing} />
{:else}
  <section class="page">
    <BackLink />
    <h1 class="page-title">{t("instances.title")}</h1>
    <LibraryStatus />
  </section>
{/if}

<style>
  .page {
    container: instance / inline-size;
    --instance-gap: 16px;
    gap: var(--instance-gap);
  }

  @media (max-height: 660px) {
    .page {
      --instance-gap: 10px;
    }
  }

  .launch-error {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 10px 6px 14px;
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--danger) 8%, var(--surface-solid));
  }

  .launch-error p {
    margin: 0;
    color: var(--danger-text);
    font-size: 14px;
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  .navigation {
    flex: none;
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

  .kit :global(.empty-state) {
    padding-block: clamp(16px, 12vh - 54px, 48px);
  }

  .content :global(.empty-state p),
  .files :global(.icon-button) {
    color: var(--text-2);
  }

  .files :global(.icon-button svg) {
    width: 18px;
    height: 18px;
  }

  /* Keep content types, list controls and Add on one line above the list. */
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
