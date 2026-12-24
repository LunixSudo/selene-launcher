<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import type { LocalServer } from "#lib/local-servers.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import type { ServerForm } from "#lib/state/servers-form.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import AddonIcon from "./AddonIcon.svelte";
  import ListSurface from "./ListSurface.svelte";
  import ServerAddonActions from "./ServerAddonActions.svelte";

  let {
    server,
    details,
    form,
    busy,
  }: { server: LocalServer; details: ServerDetails; form: ServerForm; busy: boolean } = $props();
  const pending = $derived(!details.addons.length && details.checking);
  const locked = $derived(busy || details.running || !!details.listError);
</script>

<section class="addons">
  {#if server.engine === "vanilla"}
    <div class="empty-state">
      <h3>{s("noAddons")}</h3>
      <p>{s("vanillaHint")}</p>
      <button
        class="pill-button primary"
        type="button"
        disabled={locked}
        onclick={() => form.change(server, "paper")}
      >
        {s("changeEngine")}
      </button>
    </div>
  {:else}
    <div class="tools">
      <input
        type="search"
        data-search
        bind:value={details.addonFilter}
        aria-label={s("findInstalled")}
        placeholder={s("findInstalled")}
      >
      {#if details.updates.length > 1 && !details.checkError}
        <button
          type="button"
          class="pill-button"
          disabled={locked || details.checking}
          onclick={() => details.updateAddons(details.updates)}
        >
          {t("instance.updateAll", { count: details.updates.length })}
        </button>
      {:else}
        <button
          class="pill-button"
          type="button"
          disabled={busy || details.checking}
          onclick={() => details.refreshAddons()}
        >
          {details.checking ? t("instance.checking") : t("instance.checkUpdates")}
        </button>
      {/if}
      <button
        class="pill-button primary add"
        type="button"
        onclick={() => (details.tab = "catalog")}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
        {t("instance.add")}
      </button>
    </div>
    {#if details.running}
      <p>{s("stopToInstall")}</p>
    {/if}
    {#if details.checkError}
      <p role="status">{s("checkFailed")} · {details.checkError}</p>
    {/if}
    <ListSurface pending={pending && !details.listError}>
      {#if details.listError}
        <p class="error" role="alert">{details.listError}</p>
        <button
          type="button"
          class="pill-button"
          disabled={busy || details.checking}
          onclick={() => details.refreshAddons()}
        >
          {t("account.retry")}
        </button>
      {:else if details.filtered.length}
        <ul class="rows reveal-rows" aria-busy={details.checking}>
          {#each details.filtered as file, index (`${file.name}:${index}`)}
            {const info = $derived(details.byHash.get(file.sha1))}
            {const title = $derived(info?.title ?? file.name)}
            <li class={["row-item", { disabled: !file.enabled }]}>
              <AddonIcon name={title} iconUrl={info?.iconUrl} waiting={details.checking && !info} />
              <div class="row-info">
                <span class="row-title" {@attach overflowTooltip(title)}>{title}</span>
                <span
                  class="row-meta"
                  {@attach info && !info.version ? overflowTooltip(file.name) : tooltip(file.name)}
                >
                  {#if info}
                    {info.source === "modrinth" ? "Modrinth" : "CurseForge"} ·
                    {info.version || file.name}
                    {#if info.update && file.enabled}
                      → <span class="update">{info.update.label}</span>
                    {/if}
                  {:else}
                    {file.enabled ? s("enabled") : s("disabled")}
                  {/if}
                </span>
              </div>
              <ServerAddonActions {details} {file} {title} {locked} />
            </li>
          {/each}
        </ul>
      {:else}
        <p class="empty-state" role="status">
          {details.addons.length ? t("instance.nothingFound") : s("noAddons")}
        </p>
      {/if}
    </ListSurface>
    <details>
      <summary>{s("installId")}</summary>
      <form
        class="tools"
        onsubmit={(e) => {
          e.preventDefault();
          void details.installAddon();
        }}
      >
        <input
          bind:value={details.project}
          aria-label={s("project")}
          placeholder={s("project")}
          pattern="[A-Za-z0-9_\-]+"
          disabled={locked}
          required
          spellcheck="false"
        >
        <button type="submit" class="pill-button" disabled={locked || !details.project.trim()}>
          {t("project.install")}
        </button>
      </form>
    </details>
  {/if}
</section>
<style>
  .addons {
    container: addons / inline-size;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .tools,
  .add {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .tools {
    flex-wrap: wrap;
  }

  .tools input {
    flex: 1 1 180px;
    min-width: 0;
    height: 40px;
    padding: 0 14px;
    color: var(--text);
    background: var(--panel-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font: inherit;
  }

  .add {
    gap: 6px;
    height: 38px;
  }

  svg {
    width: 17px;
    height: 17px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  p,
  summary {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  summary {
    cursor: pointer;
    width: fit-content;
  }

  summary:hover {
    color: var(--text);
  }

  details .tools,
  .empty-state button {
    margin-top: 12px;
  }

  p.empty-state {
    padding: 18px 0;
    text-align: center;
  }

  .row-item {
    transition:
      opacity 150ms var(--ease),
      background 150ms var(--ease);
  }

  .disabled {
    opacity: 0.55;
  }

  .update {
    color: var(--accent-fg);
  }

  .error {
    color: var(--danger-text);
  }

  @container addons (max-width: 500px) {
    li {
      gap: 7px;
      flex-wrap: wrap;
    }
    .row-info {
      min-width: 110px;
    }
    .update {
      font-size: 12px;
    }
  }
</style>
