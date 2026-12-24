<script lang="ts">
  import { untrack } from "svelte";
  import type { ContentKind, ProjectRef } from "#lib/api.ts";
  import { externalLinks, openExternal } from "#lib/external-links.svelte.ts";
  import { relativeTime } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { fold, imageReady } from "#lib/list-motion.ts";
  import { renderMarkup } from "#lib/markup.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { ProjectDetails, type ProjectView } from "#lib/state/project-details.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import Segmented from "./Segmented.svelte";

  let {
    open = $bindable(),
    instanceId,
    kind,
    world = null,
    project,
    installedFile = null,
    installedVersion = null,
    fallbackTitle = "",
    startOn = "about",
    onchange,
  }: {
    open: boolean;
    instanceId: string;
    kind: ContentKind;
    world?: string | null;
    project: ProjectRef;
    /** File to replace when a version is picked; without it the dialog only shows info. */
    installedFile?: string | null;
    installedVersion?: string | null;
    fallbackTitle?: string;
    startOn?: ProjectView;
    onchange?: () => void;
  } = $props();

  const views = $derived([
    { value: "about" as const, label: t("project.about") },
    { value: "versions" as const, label: t("project.versions") },
  ]);

  const details = $derived(
    open
      ? new ProjectDetails(
          {
            instanceId,
            kind,
            world,
            installedFile,
            installedVersion,
            project: { source: project.source, id: project.id },
          },
          startOn,
          () => {
            onchange?.();
            open = false;
          },
        )
      : null,
  );
  const page = $derived(details?.page.value);
  const gallery = $derived([...new Set(page?.gallery)]);

  $effect(() => {
    const current = details;
    return untrack(() => current?.start());
  });
</script>

{#snippet retry(message: string, request: () => void)}
  <div class="retry">
    <p class="error" role="alert">{message}</p>
    <button type="button" class="pill-button" onclick={request}>{t("account.retry")}</button>
  </div>
{/snippet}

<Dialog bind:open title={page?.title ?? fallbackTitle} width={720} onsubmit={() => (open = false)}>
  {#if details}
    {const card = $derived(details)}
    {const versions = $derived(card.versions.value)}
    <div class="head">
      {#if page?.iconUrl}
        <img class="icon fade-image" src={page.iconUrl} alt="" onload={imageReady}>
      {/if}
      <p class="summary">{page?.description ?? ""}</p>
      <Segmented
        bind:value={() => card.view, (view) => card.select(view)}
        options={views}
        name="project-view"
        label={page?.title ?? fallbackTitle}
      />
    </div>

    {#if card.installError}
      <p class="error" role="alert">{card.installError}</p>
    {/if}

    <div class="scroll" {@attach externalLinks} {@attach scrollFade}>
      {#if card.view === "about"}
        {#if page}
          {#if gallery.length > 0}
            <div class="gallery reveal">
              {#each gallery as url (url)}
                <img class="fade-image" src={url} alt="" loading="lazy" onload={imageReady}>
              {/each}
            </div>
          {/if}
          <div class="markup reveal">{@html renderMarkup(page.body, page.format)}</div>
        {:else if card.page.error}
          {@render retry(card.page.error, () => card.page.load())}
        {:else}
          <p class="muted" role="status">{t("instance.loadingMore")}</p>
        {/if}
      {:else if card.versions.error}
        {@render retry(card.versions.error, () => card.versions.load())}
      {:else if !versions}
        <p class="muted" role="status">{t("instance.loadingMore")}</p>
      {:else if versions.length === 0}
        <p class="muted reveal">{t("project.noVersions")}</p>
      {:else}
        <ul class="versions reveal-rows">
          {#each versions as version (version.id)}
            {const current = $derived(version.versionNumber === installedVersion)}
            {const log = $derived(card.expanded?.id === version.id ? card.expanded.log : undefined)}
            {const changelog = $derived(log?.value)}
            <li>
              <div class="version">
                <div class="row-info">
                  <span class="row-title">
                    {version.name}
                    {#if version.channel !== "release"}
                      <span class="channel {version.channel}">
                        {t(`project.channels.${version.channel}`)}
                      </span>
                    {/if}
                  </span>
                  <span class="row-meta">
                    {version.published ? relativeTime(version.published) : version.versionNumber}
                  </span>
                </div>
                <button
                  type="button"
                  class="pill-button"
                  aria-expanded={!!log}
                  onclick={() => card.toggleChangelog(version)}
                >
                  {t("project.showChangelog")}
                </button>
                {#if installedFile}
                  <button
                    type="button"
                    class="pill-button primary"
                    disabled={current || card.busy !== null}
                    onclick={() => card.install(version)}
                  >
                    {current
                      ? t("project.installed")
                      : card.busy === version.id
                        ? t("project.installing")
                        : t("project.install")}
                  </button>
                {/if}
              </div>
              {#if log?.error}
                {@render retry(log.error, () => log?.load())}
              {:else if changelog !== undefined}
                <div class="notes" transition:fold>
                  {#if changelog.trim()}
                    <div class="markup changelog">
                      {@html renderMarkup(
                        changelog,
                        project.source === "modrinth" ? "markdown" : "html",
                      )}
                    </div>
                  {:else}
                    <p class="muted">{t("project.noChangelog")}</p>
                  {/if}
                </div>
              {:else if log}
                <p class="muted" role="status">{t("instance.loadingMore")}</p>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#snippet actions()}
    {#if page}
      <button type="button" onclick={() => page && openExternal(page.pageUrl)}>
        {t("project.openSite")}
      </button>
    {/if}
    <button type="submit" class="primary">{t("project.close")}</button>
  {/snippet}
</Dialog>

<style>
  .retry,
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .icon {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 10px;
  }

  .summary {
    flex: 1;
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }

  .scroll {
    max-height: min(60vh, 520px);
    overflow-y: auto;
  }

  .gallery {
    display: flex;
    gap: 8px;
    margin-bottom: 12px;
    overflow-x: auto;
  }

  .gallery img {
    flex: none;
    height: 140px;
    border-radius: var(--radius-sm);
  }

  .markup {
    user-select: text;
    font-size: 13px;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }

  .markup :global(img) {
    max-width: 100%;
    height: auto;
  }

  .markup :global(a) {
    color: var(--accent-fg);
  }

  .markup :global(h1),
  .markup :global(h2),
  .markup :global(h3) {
    font-family: var(--font-display);
    font-weight: var(--display-weight);
  }

  .markup :global(pre),
  .markup :global(code) {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 12px;
  }

  .versions {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .versions li {
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }

  .version {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .channel {
    margin-left: 6px;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--field);
    color: var(--text-muted);
    font-size: 11px;
  }

  .channel.beta {
    color: #c98a00;
  }

  .channel.alpha {
    color: var(--danger);
  }

  .notes {
    display: flow-root;
  }

  .changelog {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    margin: 0;
    color: var(--danger);
  }
</style>
