<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { coverOf } from "#lib/appearance.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import ContextMenu, { closedJustNowBy } from "#lib/components/ContextMenu.svelte";
  import Dialog from "#lib/components/Dialog.svelte";
  import Select from "#lib/components/Select.svelte";
  import ServerResourcePack from "#lib/components/ServerResourcePack.svelte";
  import ServerWorkspace from "#lib/components/ServerWorkspace.svelte";
  import { externalLinks } from "#lib/external-links.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { engines, type LocalServer } from "#lib/local-servers.ts";
  import { serverLibrary } from "#lib/state/server-library.svelte.ts";
  import { engineOptions } from "#lib/state/servers-form.svelte.ts";
  import { ServersPage } from "#lib/state/servers-page.svelte.ts";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  const screen = new ServersPage();
  const { form } = screen;
  const details = $derived(screen.details);
  const busy = $derived(screen.busy);
  const running = $derived(details.running);
  const servers = $derived(serverLibrary.servers);
  const requested = $derived(page.url.searchParams.get("server"));
  const selected = $derived(servers.find((item) => item.id === requested));
  const selectedId = $derived(selected?.id);
  const selectedEngine = $derived(selected?.engine);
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
    untrack(() => void screen.select(target, id, engine));
  });

  function actionsFor(item: LocalServer, trigger: HTMLButtonElement) {
    if (closedJustNowBy(trigger)) return;
    const rect = trigger.getBoundingClientRect();
    menuFor = item;
    menuPosition = { x: rect.right - 200, y: rect.bottom + 4 };
  }
</script>

<section class="page server-page">
  <header>
    {#if requested}
      <a class="back-link" href="/servers"
        ><svg aria-hidden="true" viewBox="0 0 16 16"><path d="M10 3L5 8l5 5" /></svg>{s("title")}</a
      >
    {:else}
      <BackLink />
    {/if}
    <div class="heading">
      <h1 class="page-title">{selected?.name ?? s("title")}</h1>
      {#if servers.length && !selected}
        <button
          class="pill-button primary"
          type="button"
          disabled={busy || !!serverLibrary.installing}
          onclick={() => form.show()}
        >
          {s("create")}
        </button>
      {/if}
    </div>
  </header>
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
  {#if serverLibrary.installing}
    <div class="panel install-progress" role="status">
      <strong>{serverLibrary.installing.name}</strong>
      <span>{s(serverLibrary.installing.stage)}</span>
    </div>
  {/if}
  {#if serverLibrary.installError}
    <p class="error" role="alert">{serverLibrary.installError}</p>
  {/if}
  {#if screen.loading && !servers.length}
    <p>{s("loading")}</p>
  {:else if !servers.length && !serverLibrary.installing && !screen.libraryError}
    <div class="empty-state">
      <h2>{s("empty")}</h2>
      <p>{s("hint")}</p>
      <button class="pill-button primary" type="button" onclick={() => form.show()}>
        {s("create")}
      </button>
    </div>
  {:else if selected}
    <article class="panel detail">
      <div class="heading">
        <div class="identity">
          <span
            class="server-art"
            style:background={coverOf(selected.id, null)}
            aria-hidden="true"
          ></span>
          <div>
            <strong>{engines[selected.engine]} {selected.version}</strong>
            <p>
              <code>127.0.0.1:{selected.port}</code>
              · {selected.memoryMb} MiB
              {#if selected.engine !== "vanilla"}
                · #{selected.build}
              {/if}
            </p>
          </div>
        </div>
        <span class="status" role="status" data-phase={details.phase}>
          {s(details.phase)}
        </span>
      </div>
      <div class="actions">
        {#if running}
          <button
            class="pill-button primary stop"
            disabled={busy || details.phase === "stopping"}
            type="button"
            onclick={() => details.stop()}
          >
            {t("instances.stop")}
          </button>
        {:else}
          <button
            class="pill-button primary"
            disabled={busy}
            type="button"
            onclick={() => details.start()}
          >
            {s("start")}
          </button>
        {/if}
        <button
          class="pill-button"
          type="button"
          onclick={() => selected && details.openFolder(selected.id)}
        >
          {s("open")}
        </button>
        <button
          class="pill-button"
          type="button"
          disabled={busy || running}
          onclick={() => selected && form.show(selected)}
        >
          {t("instances.edit")}
        </button>
        <button
          type="button"
          class="icon-button more"
          aria-label={t("instances.actions")}
          disabled={busy}
          aria-haspopup="menu"
          onclick={(e) => selected && actionsFor(selected, e.currentTarget)}
        >
          {@render dots()}
        </button>
      </div>
    </article>
    <section class="panel detail">
      <h2>{s("console")}</h2>
      {#if running || details.lines.length}
        <textarea
          class="console-output"
          bind:this={details.output}
          aria-label={s("console")}
          readonly
          rows="8"
          value={details.lines.join("\n")}
        ></textarea>
        <form
          class="command-row"
          onsubmit={(event) => {
            event.preventDefault();
            void details.sendCommand();
          }}
        >
          <input
            bind:value={details.command}
            onkeydown={(event) => details.complete(event)}
            aria-label={s("command")}
            placeholder={s("command")}
            maxlength="2048"
            disabled={!running || details.phase === "stopping"}
            spellcheck="false"
          >
          <button
            class="pill-button"
            disabled={busy || !running || !details.command.trim() || details.phase === "stopping"}
            type="submit"
          >
            {t("report.send")}
          </button>
        </form>
      {:else}
        <p>{s("consoleIdle")}</p>
      {/if}
    </section>
    {#if selected.engine !== "vanilla"}
      <section class="panel detail">
        <h2>{s("addons")}</h2>
        <p>{s("addonHint")}</p>
        <form
          class="command-row"
          onsubmit={(event) => {
            event.preventDefault();
            void details.installAddon();
          }}
        >
          <input
            aria-label={s("project")}
            bind:value={details.project}
            placeholder={s("project")}
            pattern="[A-Za-z0-9_\-]+"
            required
            disabled={busy || running}
            spellcheck="false"
          >
          <button
            class="pill-button"
            type="submit"
            disabled={busy || running || !details.project.trim()}
          >
            {t("project.install")}
          </button>
        </form>
        {#if details.addons.length}
          <ul>
            {#each details.addons as item (item.name + item.enabled)}
              <li>
                <label class="toggle">
                  <input
                    type="checkbox"
                    checked={item.enabled}
                    disabled={busy || running}
                    onchange={(e) => {
                      e.currentTarget.checked = item.enabled;
                      void details.toggleAddon(item);
                    }}
                  >{item.name}
                </label>
              </li>
            {/each}
          </ul>
        {:else}
          <p>{s("noAddons")}</p>
        {/if}
      </section>
    {/if}
    {#key selected.id}
      <ServerResourcePack id={selected.id} version={selected.version} {running} />
      <ServerWorkspace id={selected.id} {running} />
    {/key}
  {:else if servers.length}
    <ul class="library-list" aria-label={s("title")}>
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
  {@const target = menuFor}
  <ContextMenu
    bind:position={menuPosition}
    items={[
      {
        label: t("instances.open"),
        icon: "M5 5h14v14H5zM9 10l3 3 3-3",
        action: () => void goto(`/servers?server=${encodeURIComponent(target.id)}`),
      },
      {
        label: s("open"),
        icon: "M3 7h7l2 2h9v10H3z",
        action: () => void details.openFolder(target.id),
      },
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
  title={form.editing ? t("instances.edit") : s("create")}
  width={460}
  onsubmit={() => form.submit()}
>
  <label class="form-field">
    <span>{t("create.name")}</span>
    <input
      bind:value={form.name}
      placeholder={form.editing ? "" : form.defaultName || t("create.namePlaceholder")}
      required={!!form.editing}
      maxlength="64"
    >
  </label>
  {#if !form.editing}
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
          <Select id="server-version" bind:value={form.version} options={form.versionOptions} />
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
    {/if}
  {/if}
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
  {#if !form.editing}
    <div class="agreement">
      <label class="toggle"
        ><input type="checkbox" bind:checked={form.consent} required>{s("eula")}</label
      >
      <a href="https://www.minecraft.net/eula" {@attach externalLinks}>EULA ↗</a>
    </div>
  {/if}
  {#if form.error}
    <p class="error" role="alert">{form.error}</p>
  {/if}
  {#snippet actions()}
    <button type="button" disabled={busy} onclick={() => form.close()}>
      {t("create.cancel")}
    </button>
    <button class="primary" type="submit" disabled={busy || !form.canSubmit}>
      {form.editing ? t("servers.save") : s("install")}
    </button>
  {/snippet}
</Dialog>

<style>
  .server-page {
    --glass: none;
    container: servers / inline-size;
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
  .identity,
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
  .identity code {
    user-select: all;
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
  .actions .more {
    margin-left: auto;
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
  .actions,
  .agreement,
  .command-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .heading {
    justify-content: space-between;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    font-size: 18px;
    overflow-wrap: anywhere;
  }
  p,
  .status {
    color: var(--text-muted);
  }
  .status {
    font-size: 13px;
    font-weight: 750;
  }
  .status[data-phase="running"] {
    color: var(--ok);
  }
  .actions .stop,
  .actions .stop:hover:enabled {
    background: var(--danger);
    color: white;
    box-shadow: none;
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
  .empty-state button {
    min-height: 40px;
    margin-top: 8px;
    padding-inline: 20px;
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
    display: grid;
    gap: 6px;
    padding: 16px 20px;
    overflow-wrap: anywhere;
  }
  .install-progress span {
    color: var(--text-muted);
  }
  .command-row input {
    flex: 1 1 150px;
    min-width: 0;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    font: inherit;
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
