<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { coverOf } from "#lib/appearance.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import ContextMenu, { closedJustNowBy } from "#lib/components/ContextMenu.svelte";
  import DetailHeader from "#lib/components/DetailHeader.svelte";
  import DetailTabs from "#lib/components/DetailTabs.svelte";
  import Dialog from "#lib/components/Dialog.svelte";
  import InstallPreviewDialog from "#lib/components/InstallPreviewDialog.svelte";
  import LaunchControl from "#lib/components/LaunchControl.svelte";
  import NameField from "#lib/components/NameField.svelte";
  import Select from "#lib/components/Select.svelte";
  import ServerAddons from "#lib/components/ServerAddons.svelte";
  import ServerCatalog from "#lib/components/ServerCatalog.svelte";
  import ServerCommand from "#lib/components/ServerCommand.svelte";
  import ServerProgress from "#lib/components/ServerProgress.svelte";
  import ServerResourcePack from "#lib/components/ServerResourcePack.svelte";
  import ServerWorkspace from "#lib/components/ServerWorkspace.svelte";
  import { externalLinks } from "#lib/external-links.svelte.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { engines, type LocalServer } from "#lib/local-servers.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { chooseServerArchive, serverImports } from "#lib/state/server-imports.svelte.ts";
  import { serverLibrary } from "#lib/state/server-library.svelte.ts";
  import { engineOptions } from "#lib/state/servers-form.svelte.ts";
  import { ServersPage } from "#lib/state/servers-page.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { goto, snapshot } from "$app/navigation";
  import { page } from "$app/state";

  const screen = new ServersPage();
  const { form } = screen;
  const details = $derived(screen.details);
  const busy = $derived(screen.busy || !!serverLibrary.installing);
  const panelId = $props.id();
  const tabs = $derived([
    { id: "console", label: s("console") },
    { id: "addons", label: s("addons") },
    { id: "catalog", label: t("instance.catalog") },
    { id: "worlds", label: s("worldPanel") },
    { id: "files", label: t("workbench.title") },
    { id: "pack", label: s("pack") },
  ] as const);
  const running = $derived(details.running);
  const phase = $derived(details.output.phase ?? "loading");
  const servers = $derived(serverLibrary.servers);
  const requested = $derived(page.url.searchParams.get("server"));
  const selected = $derived(servers.find((item) => item.id === requested));
  const selectedId = $derived(selected?.id);
  const selectedEngine = $derived(selected?.engine);
  const selectedVersion = $derived(selected?.version);
  const selectedBuild = $derived(selected?.build);
  const failure = $derived.by(() => {
    const failed = serverLibrary.failure;
    if (!selected || (failed && "id" in failed.draft && failed.draft.id === selected.id))
      return failed;
    return null;
  });

  snapshot({
    id: "server-detail",
    capture: () => details.capture(),
    restore: (view) => details.restore(view),
  });
  let menuFor = $state<LocalServer>();
  let menuPosition = $state<{ x: number; y: number } | null>(null);

  onMount(() => {
    void screen.loadLibrary();
    return () => screen.dispose();
  });

  $effect(() => {
    const target = requested;
    const id = selectedId;
    const engine = selectedEngine;
    const version = selectedVersion;
    const build = selectedBuild;
    untrack(() => void screen.select(target, id, engine, version, build));
  });

  $effect(() => {
    const archive = serverImports.pending;
    if (!archive || requested || screen.loading || busy || form.open) return;
    serverImports.pending = null;
    untrack(() => void form.importArchive(archive));
  });

  function actionsFor(item: LocalServer, trigger: HTMLButtonElement) {
    if (closedJustNowBy(trigger)) return;
    const rect = trigger.getBoundingClientRect();
    menuFor = item;
    menuPosition = { x: rect.right - 200, y: rect.bottom + 4 };
  }
</script>

<section class={["page server-page", { library: !selected }]}>
  {#if selected}
    <DetailHeader
      href="/servers"
      back={s("title")}
      itemId={selected.id}
      name={selected.name}
      engine={engines[selected.engine]}
      version={selected.version}
    >
      {#snippet facts()}
        <span class="status" role="status" data-phase={phase}>{s(phase)}</span>
      {/snippet}
      <button
        type="button"
        class="round"
        disabled={busy || running}
        aria-label={t("instances.edit")}
        {@attach tooltip(t("instances.edit"))}
        onclick={() => selected && form.show(selected)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.edit} /></svg>
      </button>
      <button
        type="button"
        class="round"
        aria-label={s("open")}
        {@attach tooltip(s("open"))}
        onclick={() => selected && details.openFolder(selected.id)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
      </button>
      <button
        type="button"
        class="round more"
        aria-label={t("instances.actions")}
        {@attach tooltip(t("instances.actions"))}
        disabled={busy}
        aria-haspopup="menu"
        onclick={(e) => selected && actionsFor(selected, e.currentTarget)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.more} /></svg>
      </button>
      <LaunchControl
        variant="detail"
        {running}
        disabled={busy || phase === "stopping"}
        label={running
          ? t(phase === "stopping" ? "instances.stopping" : "instances.stop")
          : s("start")}
        onclick={() => (running ? details.stop() : details.start())}
      />
      <button
        class="change-engine"
        type="button"
        disabled={busy || running}
        aria-haspopup="dialog"
        onclick={() => selected && form.change(selected)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M3 8h17l-4-4M21 16H4l4 4" />
        </svg>
        <span>{s("changeEngine")}</span>
      </button>
    </DetailHeader>
  {:else}
    <header>
      {#if requested}
        <a class="back-link" href="/servers">
          <svg aria-hidden="true" viewBox="0 0 16 16"><path d="M10 3L5 8l5 5" /></svg>
          {s("title")}
        </a>
      {:else}
        <BackLink />
      {/if}
      <div class="heading">
        <h1 class="page-title">{s("title")}</h1>
        <div class="library-actions">
          <button
            class="pill-button"
            type="button"
            aria-haspopup="dialog"
            disabled={busy || serverImports.checking || screen.loading}
            onclick={chooseServerArchive}
            {@attach tooltip(s("archiveFormat"))}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4.5v10M8 10.5l4 4 4-4M5 19.5h14" />
            </svg>
            {serverImports.checking ? s("loading") : t("workbench.importZip")}
          </button>
          {#if servers.length || failure}
            <button
              class="pill-button primary"
              type="button"
              disabled={busy}
              onclick={() => form.show()}
            >
              {s("create")}
            </button>
          {/if}
        </div>
      </div>
    </header>
  {/if}
  {#if screen.libraryError}
    <div class="library-error" role="alert">
      <p class="error">{screen.libraryError}</p>
      <button type="button" class="pill-button" onclick={() => screen.loadLibrary()}>
        {t("account.retry")}
      </button>
    </div>
  {/if}
  {#if details.error && !form.open}
    <p class="error" role="alert">{details.error}</p>
  {/if}
  {#if serverLibrary.installing && (!selected || serverLibrary.installing.id === selected.id)}
    <div class="panel install-progress reveal">
      <ServerProgress installation={serverLibrary.installing} />
    </div>
  {:else if failure}
    {const { name, engine, version } = $derived(failure.draft)}
    {const software = $derived(`${engines[engine]} ${version}`)}
    <div class={servers.length ? "panel install-failure" : "empty-state reveal"}>
      <div class="failure-message" role="alert">
        <h2>{name === software || name === version ? software : `${name} · ${software}`}</h2>
        <p>{failure.message}</p>
      </div>
      <div class="failure-actions">
        <button
          type="button"
          class="pill-button primary"
          aria-haspopup="dialog"
          disabled={busy || (selected && running) || screen.loading}
          onclick={() => form.retryInstallation()}
        >
          {t("account.retry")}
        </button>
        <button
          type="button"
          class="pill-button dismiss"
          onclick={() => (serverLibrary.failure = null)}
        >
          {t("account.dismiss")}
        </button>
      </div>
    </div>
  {/if}
  {#if screen.loading && !servers.length && !failure && !serverLibrary.installing}
    <p role="status">{s("loading")}</p>
  {:else if !servers.length && !failure && !serverLibrary.installing && !screen.libraryError}
    <div class="empty-state reveal">
      <h2>{s("empty")}</h2>
      <p>{s("hint")}</p>
      <button class="pill-button primary" type="button" onclick={() => form.show()}>
        {s("create")}
      </button>
    </div>
  {:else if selected}
    <DetailTabs
      {tabs}
      value={details.tab}
      {panelId}
      label={selected.name}
      onselect={(tab) => (details.tab = tab)}
    />
    {#key selected.id + selected.engine + selected.version}
      {#if details.removing}
        <ConfirmDialog
          bind:open={details.removeOpen}
          title={t("instance.remove")}
          message={`${details.removing.name} · ${s("removeHint")}`}
          confirmLabel={t("instance.remove")}
          onconfirm={() => details.removeAddon()}
        />
      {/if}
      {#if details.tab !== "catalog"}
        {#key details.tab}
          <div
            id={panelId}
            class="server-content reveal-panel"
            role="tabpanel"
            aria-labelledby={`${panelId}-${details.tab}`}
            {@attach scrollFade}
          >
            {#if details.tab === "console"}
              <section class="panel detail">
                <div class="heading">
                  <button
                    type="button"
                    class="address"
                    aria-label={s("copyAddress")}
                    title={s("copyAddress")}
                    onclick={() => selected && details.copyAddress(selected.port)}
                  >
                    <code>127.0.0.1:{selected.port}</code>
                    <svg viewBox="0 0 20 20" aria-hidden="true">
                      {#if details.copied}
                        <path d="M4 10l4 4 8-9" />
                      {:else}
                        <rect x="7" y="7" width="10" height="10" rx="2" />
                        <path d="M4 13H3V5a2 2 0 012-2h8v1" />
                      {/if}
                    </svg>
                  </button>
                  <span class="spec">
                    {selected.memoryMb} MiB
                    {#if selected.engine !== "vanilla"}
                      · {engines[selected.engine]} #{selected.build}
                    {/if}
                  </span>
                </div>
                {#if running || details.output.lines.length}
                  <textarea
                    class="console-output"
                    bind:this={details.output.element}
                    bind:offsetHeight={details.output.height}
                    aria-label={s("console")}
                    readonly
                    rows="8"
                    value={details.output.lines.join("\n")}
                  ></textarea>
                {:else}
                  <p class="reveal">{s("consoleIdle")}</p>
                {/if}
                {#key details}
                  <ServerCommand {details} {busy} />
                {/key}
              </section>
            {:else if details.tab === "addons"}
              <ServerAddons server={selected} {details} {form} {busy} />
            {:else if details.tab === "pack"}
              <ServerResourcePack
                id={selected.id}
                version={selected.version}
                running={running || busy}
              />
            {:else}
              <ServerWorkspace
                version={selected.version}
                id={selected.id}
                running={running || busy}
                worlds={details.tab === "worlds"}
                onchanged={() => details.refreshAddons()}
              />
            {/if}
          </div>
        {/key}
      {/if}
      {#if details.catalog.opened}
        <div
          id={details.tab === "catalog" ? panelId : undefined}
          class="server-content catalog reveal-panel"
          role="tabpanel"
          aria-labelledby={`${panelId}-catalog`}
          hidden={details.tab !== "catalog"}
          {@attach scrollFade}
        >
          <ServerCatalog server={selected} {details} {form} {busy} />
        </div>
        {#if !details.installs.hosted}
          <InstallPreviewDialog queue={details.installs} />
        {/if}
      {/if}
    {/key}
  {:else if servers.length}
    <ul class="library-list reveal-rows" aria-label={s("title")}>
      {#each servers as item (item.id)}
        <li class="server-row">
          <a class="server-link" href={`/servers?server=${encodeURIComponent(item.id)}`}>
            <span
              class="server-art"
              style:background={coverOf(item.id, null)}
              aria-hidden="true"
            ></span>
            <span class="identity-text">
              <strong>{item.name}</strong>
              <span>{engines[item.engine]} {item.version}</span>
            </span>
            <code>127.0.0.1:{item.port}</code>
            <svg class="chevron" aria-hidden="true" viewBox="0 0 16 16">
              <path d="m6 3 5 5-5 5" />
            </svg>
          </a>
          <button
            type="button"
            class="icon-button more"
            aria-haspopup="menu"
            aria-label={`${t("instances.actions")} · ${item.name}`}
            onclick={(e) => actionsFor(item, e.currentTarget)}
          >
            {@render dots()}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#snippet dots()}
  <svg aria-hidden="true" viewBox="0 0 24 24" fill="currentColor">
    <circle cx="5" cy="12" r="1.7" />
    <circle cx="12" cy="12" r="1.7" />
    <circle cx="19" cy="12" r="1.7" />
  </svg>
{/snippet}

{#if menuFor}
  {const target = $derived(menuFor)}
  <ContextMenu
    bind:position={menuPosition}
    items={[
      ...(selected?.id === target.id
        ? [
            {
              label: s("copyAddress"),
              icon: "M9 9h11v11H9zM5 15H4V4h11v1",
              action: () => void details.copyAddress(target.port),
            },
          ]
        : [
            {
              label: t("instances.open"),
              icon: UI_ICONS.open,
              action: () => void goto(`/servers?server=${encodeURIComponent(target.id)}`),
            },
            {
              label: s("open"),
              icon: UI_ICONS.folder,
              action: () => void details.openFolder(target.id),
            },
          ]),
      {
        label: s("deleteServer"),
        icon: "M4 7h16M9 7V4h6v3M7 7l1 14h8l1-14M10 10v7m4-7v7",
        danger: true,
        disabled: selected?.id === target.id && running,
        action: () => void screen.confirmRemoval(target),
      },
    ]}
  />
{/if}

<Dialog
  bind:open={screen.removalOpen}
  title={s("deleteServer")}
  onsubmit={() => screen.trashServer()}
>
  {#if screen.removal}
    <p>{s("trashHint")}</p>
    <label class="form-field"
      ><span>{s("typeName")} <strong>{screen.removal.name}</strong></span>
      <input
        bind:value={screen.removalName}
        disabled={busy || screen.removalStatus === "blocked"}
        autocomplete="off"
        spellcheck="false"
        required
      >
    </label>
  {/if}
  {#if screen.removalError}
    <p class="error" role="alert">{screen.removalError}</p>
  {/if}
  {#snippet actions()}
    <button type="button" disabled={busy} onclick={() => (screen.removalOpen = false)}>
      {t("create.cancel")}
    </button>
    <button type="submit" class="danger" disabled={!screen.canRemove}>
      {s("deleteServer")}
    </button>
  {/snippet}
</Dialog>

<Dialog
  bind:open={form.open}
  title={form.changing
    ? s("changeEngine")
    : form.editing
      ? t("instances.edit")
      : form.archive
        ? s("importTitle")
        : s("create")}
  width={460}
  onsubmit={() => form.submit()}
>
  {#if form.changing}
    <p class="current-engine">
      <strong>{form.changing.name}</strong> {engines[form.changing.engine]} ·
      {form.changing.version}
    </p>
  {:else}
    <NameField
      label={t("create.name")}
      requested={form.requestedName}
      resolved={form.resolvedName}
      bind:value={form.name}
      placeholder={form.editing ? "" : form.defaultName || t("create.namePlaceholder")}
      required={!!form.editing}
    />
  {/if}
  {#if form.archive?.engine}
    <p class="current-engine">{engines[form.engine]} · Minecraft {form.version}</p>
    {#if form.versionsLoading}
      <span role="status">{s("loading")}</span>
    {:else if !form.versions.includes(form.version)}
      <p class="error" role="alert">{form.versionError || t("workbench.incompatibleArchive")}</p>
      <button type="button" class="retry-version" onclick={() => form.loadVersions(form.engine)}>
        {t("account.retry")}
      </button>
    {/if}
  {:else if !form.editing}
    {#if form.archive}
      <p class="archive-note">{s("matchVersion")}</p>
    {/if}
    <div class="form-pair">
      <div class="form-field">
        <label for="server-engine">{s("engine")}</label>
        <Select
          id="server-engine"
          bind:value={() => form.engine, (choice) => void form.loadVersions(choice)}
          options={engineOptions}
        />
      </div>
      <div class="form-field">
        <label for={form.versions.length ? "server-version" : undefined}>Minecraft</label>
        {#if form.versions.length}
          <Select
            id="server-version"
            bind:value={() => form.version, (value) => form.chooseVersion(value)}
            placeholder={form.version || s("chooseVersion")}
            options={form.versionOptions}
          />
        {:else if form.versionsLoading}
          <span class="loading-version" role="status">{s("loading")}</span>
        {:else}
          <button
            class="retry-version"
            type="button"
            onclick={() => void form.loadVersions(form.engine)}
          >
            {t("account.retry")}
          </button>
        {/if}
      </div>
    </div>
    {#if !form.versionsLoading && !form.versions.length}
      <p class="error" role="alert">{form.versionError || t("modpacks.noVersions")}</p>
    {:else if form.version && form.versions.length && !form.versions.includes(form.version)}
      <p class="error" role="alert">{s("versionUnavailable")}</p>
    {/if}
  {/if}
  {#if form.changing}
    {#if form.downgrade}
      <p class="error reveal">{s("olderVersion")}</p>
      <label class="toggle"
        ><input type="checkbox" required bind:checked={form.consent}>{s("cleanWorld")}</label
      >
    {:else}
      <p class="switch-note reveal">{s("engineHint")}</p>
      {#if form.replacesAddons}
        <p class="switch-note reveal">{s("keepAddons")}</p>
      {/if}
    {/if}
  {:else}
    <div class="form-pair">
      <label class="form-field"
        ><span>{s("port")}</span>
        <input type="number" bind:value={form.port} min="1" max="65535" required>
      </label>
      <label class="form-field"
        ><span>{s("memory")}</span>
        <input type="number" bind:value={form.memoryMb} min="512" max={form.maxMemory} required>
      </label>
    </div>
    {#if form.archive}
      <p class="archive-note">{s("archiveTrust")}</p>
    {/if}
    {#if form.supportsPaper}
      <label class="toggle">
        <input type="checkbox" bind:checked={form.includePaper}>
        {s("paperInclude")}
      </label>
    {/if}
    {#if !form.editing}
      <div class="agreement">
        <label class="toggle"
          ><input type="checkbox" bind:checked={form.consent} required>{s("eula")}</label
        >
        <a href="https://www.minecraft.net/eula" {@attach externalLinks}>EULA ↗</a>
      </div>
    {/if}
  {/if}
  {#if form.error}
    <p class="error" role="alert">{form.error}</p>
  {/if}
  {#snippet actions()}
    <button type="button" disabled={busy} onclick={() => form.close()}>
      {t("create.cancel")}
    </button>
    <button class="primary" type="submit" disabled={busy || !form.canSubmit}>
      {form.changing ? t("changeVersion.apply") : form.editing ? t("servers.save") : s("install")}
    </button>
  {/snippet}
</Dialog>

<style>
  .server-page {
    container: servers / inline-size;
    min-height: 0;
  }
  @media (max-height: 660px) {
    .server-page {
      gap: 10px;
    }
  }
  .server-page.library {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-auto-rows: max-content;
    align-content: start;
    min-height: 0;
    overflow: auto;
    padding: 0 4px 24px;
  }
  .server-page :global(.panel),
  .library-list {
    background: var(--panel-bg);
  }
  .page-title {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .library-list {
    display: block;
    padding: 4px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
  }
  .server-row,
  .server-link,
  .library-error {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .server-row + .server-row {
    border-top: 1px solid var(--border);
  }
  .server-link {
    flex: 1;
    min-width: 0;
    padding: 12px 6px;
    border-radius: var(--radius-sm);
    color: var(--text);
    text-decoration: none;
  }
  .server-link:hover,
  .server-link:focus-visible {
    background: var(--field);
  }
  .server-art {
    flex: none;
    width: 72px;
    height: 48px;
    border-radius: var(--radius-sm);
    image-rendering: pixelated;
  }
  .identity-text {
    display: grid;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .identity-text strong {
    overflow-wrap: anywhere;
  }
  .identity-text span,
  .server-link code,
  .chevron {
    font-size: 13px;
    color: var(--text-muted);
  }
  .chevron {
    width: 15px;
    height: 15px;
    stroke: currentColor;
    stroke-width: 1.6;
    fill: none;
  }
  .more svg {
    width: 18px;
    height: 18px;
  }
  .round.more path {
    stroke-width: 3;
  }
  @container servers (width < 690px) {
    .server-link {
      flex-wrap: wrap;
    }
    .server-row,
    .server-link {
      gap: 8px;
    }
    .server-art {
      width: 50px;
      height: 42px;
    }
  }
  header {
    display: grid;
    gap: 4px;
    padding-top: 8px;
  }
  .detail {
    gap: 12px;
    padding: 18px 20px;
  }
  .heading,
  .agreement {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .heading {
    justify-content: space-between;
  }
  .library-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-left: auto;
  }
  .library-actions .pill-button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
  }
  .library-actions svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .archive-note {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.45;
  }
  .empty-state button {
    min-height: 40px;
    margin-top: 8px;
    padding-inline: 20px;
  }
  .change-engine {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: var(--target-height);
    min-width: var(--target-width);
    max-width: 100%;
    padding: 0 16px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--target-fill);
    color: var(--text);
    font-size: 13.5px;
    font-weight: 750;
    transition:
      background 150ms var(--ease),
      transform 260ms var(--spring);
  }
  .change-engine span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .change-engine svg {
    flex: none;
    width: 16px;
    height: 16px;
    stroke: currentColor;
    fill: none;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .change-engine:hover:enabled {
    background: var(--surface-hover);
  }
  .change-engine:active:enabled {
    transform: scale(0.97);
  }
  .spec {
    font-size: 13px;
    color: var(--text-2);
  }
  .address {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: none;
    padding: 0;
    cursor: pointer;
    background: transparent;
    color: inherit;
    font: inherit;
  }
  .address svg {
    width: 14px;
    height: 14px;
    stroke: currentColor;
    fill: none;
    stroke-width: 1.55;
  }
  .address:hover {
    color: var(--accent-fg);
  }
  .server-content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: 8px;
  }
  .current-engine {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    color: var(--text-muted);
    font-size: 13px;
  }
  .current-engine strong {
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .switch-note {
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    overflow-wrap: anywhere;
  }
  p {
    color: var(--text-muted);
  }
  .status {
    color: var(--text-2);
  }
  .status[data-phase="running"] {
    color: var(--ok);
  }
  .agreement a {
    color: var(--accent-fg);
    font-size: 13px;
  }
  .empty-state {
    position: relative;
    display: grid;
    isolation: isolate;
    align-content: center;
    justify-items: start;
    gap: 12px;
    min-height: clamp(250px, 35cqi, 350px);
    padding: clamp(24px, 5cqi, 54px);
    overflow: hidden;
    border-radius: var(--radius-lg);
    background: #17172f;
    color: white;
    text-align: left;
  }
  .empty-state::before {
    position: absolute;
    inset: 0;
    z-index: -1;
    background:
      linear-gradient(
        90deg,
        #17172f 1%,
        rgb(23 23 47 / 0.9) 38%,
        rgb(23 23 47 / 0.68) 62%,
        transparent 98%
      ),
      url("/covers/snowfall.png") center 48% / cover;
    image-rendering: pixelated;
    content: "";
  }
  .empty-state h2 {
    font-family: var(--font-display);
    font-size: clamp(22px, 2.8cqi, 30px);
    font-weight: var(--display-weight);
  }
  .empty-state p {
    max-width: min(390px, 68%);
    color: #e4e3f7;
    font-size: 15px;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .form-pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .form-field,
  .form-field input {
    min-width: 0;
  }
  .loading-version {
    display: flex;
    align-items: center;
    min-height: 36px;
    padding-inline: 12px;
    background: var(--field);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .retry-version {
    min-height: 36px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    font: inherit;
    color: var(--text);
  }
  .retry-version:hover {
    background: var(--surface-hover);
  }
  .install-progress {
    padding: 16px 20px;
  }
  .install-failure,
  .failure-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .install-failure {
    padding: 14px 18px;
    flex-wrap: wrap;
  }
  .failure-message {
    display: grid;
    min-width: 0;
    gap: 10px;
    overflow-wrap: anywhere;
  }
  .install-failure .failure-message {
    flex: 1 1 280px;
    gap: 4px;
  }
  .install-failure h2 {
    font-size: 15px;
  }
  .install-failure p {
    color: var(--danger-text);
  }
  .empty-state .dismiss {
    color: white;
    background: rgb(255 255 255 / 0.1);
  }
  .empty-state .dismiss:hover {
    background: rgb(255 255 255 / 0.18);
  }
  .console-output {
    margin: 0;
    min-height: 5rem;
    max-height: 24rem;
    width: 100%;
    box-sizing: border-box;
    padding: 12px;
    overflow: auto;
    resize: vertical;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font:
      12px / 1.55 ui-monospace,
      monospace;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
  }
  .status[data-phase="failed"],
  .error {
    color: var(--danger-text);
    overflow-wrap: anywhere;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 8px;
    overflow-wrap: anywhere;
  }
</style>
