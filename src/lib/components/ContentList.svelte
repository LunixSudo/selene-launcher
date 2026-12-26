<script lang="ts">
  import type { InstalledFile, ProjectRef } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { notify } from "#lib/notify.ts";
  import {
    contentGroups,
    filterContent,
    groupNames,
    hasWarning,
    PREFETCH_DISTANCE,
    ROW_STEP,
  } from "#lib/state/content-row.svelte.ts";
  import { DeferredRows } from "#lib/state/deferred-rows.svelte.ts";
  import type { InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { filesBusy, library } from "#lib/state/instances.svelte.ts";
  import { Optifine } from "#lib/state/optifine.svelte.ts";
  import AddonIcon from "./AddonIcon.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenu, { closedJustNowBy, type MenuItem } from "./ContextMenu.svelte";
  import ListSurface from "./ListSurface.svelte";
  import ProjectDialog from "./ProjectDialog.svelte";
  import QuickFilter from "./QuickFilter.svelte";

  let {
    list,
    refresh,
    query = $bindable(""),
  }: { list: InstalledContent; refresh: number; query?: string } = $props();

  const { instanceId, kind, world } = $derived(list);
  const rows = new DeferredRows('[role="tabpanel"]', "li", PREFETCH_DISTANCE);
  const viewportHeight = window.innerHeight;
  const files = $derived(list.visibleFiles);
  const matches = $derived(files && filterContent(files, query));
  const checkingFiles = $derived(list.loading);
  const pending = $derived(!matches?.length && checkingFiles);
  const sizes = $derived(
    new Intl.NumberFormat(locale(), {
      style: "unit",
      unit: "kilobyte",
      maximumFractionDigits: 0,
    }),
  );
  const updates = $derived(list.updates);
  const details = $derived(list.details);

  const instance = $derived(library.byId.get(instanceId));
  const gameVersion = $derived(instance?.version ?? "");
  const forgeVersion = $derived(
    kind === "mod" && instance?.loader?.loader === "forge" ? gameVersion : null,
  );
  const optifine = $derived(forgeVersion ? new Optifine(list) : null);

  $effect(() => optifine?.connect());
  $effect(() => optifine?.filesChanged(list.files));

  let watchAttempt = $state(0);
  $effect(() => {
    void watchAttempt;
    return list.watch();
  });
  $effect(() => list.sync(filesBusy(instanceId), refresh));

  async function toggle(file: InstalledFile, input: HTMLInputElement) {
    if (!file.enabled && file.fitsVersion === false) {
      input.checked = false;
      list.enabling = file;
      list.warning = true;
      return;
    }
    const current = list;
    try {
      await current.setEnabled(file, !file.enabled);
    } catch (err) {
      if (list === current) input.checked = file.enabled;
      current.error = describeError(err);
    }
  }

  async function updateAll() {
    const current = list;
    const count = await current.updateAll();
    if (count > 0) {
      const name = library.byId.get(current.instanceId)?.name ?? "";
      void notify({
        kind: "success",
        title: t("notify.modsUpdated"),
        body: t("notify.modsUpdatedBody", { name, count }),
      });
    }
  }

  const missing = $derived.by(() => {
    const projects = new Map<string, ProjectRef>();
    for (const file of files ?? []) {
      if (!file.enabled) {
        continue;
      }
      for (const issue of file.issues) {
        if (issue.kind === "requires") {
          projects.set(issue.project.id, issue.project);
        }
      }
    }
    return [...projects.values()];
  });

  function openMenu(file: InstalledFile, event: MouseEvent) {
    const trigger = event.currentTarget as HTMLElement;
    if (closedJustNowBy(trigger)) {
      return;
    }
    const rect = trigger.getBoundingClientRect();
    list.menuFile = file;
    list.menuAt = { x: rect.left, y: rect.bottom + 4 };
  }

  const menu = $derived.by((): MenuItem[] => {
    const current = list;
    const file = current.menuFile;
    if (!file) {
      return [];
    }
    return [
      {
        label: t("content.details"),
        icon: UI_ICONS.open,
        disabled: !file.project,
        action: () => current.show(file, "about"),
      },
      {
        label: t("content.changeVersion"),
        icon: UI_ICONS.backup,
        disabled: !file.project,
        action: () => current.show(file, "versions"),
      },
      {
        label: t("instance.remove"),
        icon: UI_ICONS.delete,
        danger: true,
        action: () => {
          current.removing = file;
          current.confirmingRemove = true;
        },
      },
    ];
  });
</script>

<div class="toolbar reveal">
  <QuickFilter bind:query label={t(`content.kinds.${kind}`)} />
  {#if optifine?.status === "installed"}
    <span class="muted">{t("content.optifineAdded")}</span>
  {:else if optifine?.status === "available" && !optifine.error}
    <button
      type="button"
      class="pill-button"
      disabled={optifine.opening || !list.canEdit}
      onclick={() => optifine?.requestOpen()}
    >
      {optifine.downloadFailed ? t("content.optifineFailed") : t("content.optifine")}
    </button>
  {/if}
  {#if missing.length > 0}
    <button
      type="button"
      class="pill-button"
      disabled={list.installingMissing || !list.canEdit}
      onclick={() => list.installMissing(missing)}
    >
      {list.installingMissing
        ? t("content.installingMissing")
        : t("content.installMissing", { count: missing.length })}
    </button>
  {/if}
  {#if updates && updates.length > 0}
    <button type="button" class="pill-button primary" disabled={!list.canEdit} onclick={updateAll}>
      {list.updating ? t("instance.updating") : t("instance.updateAll", { count: updates.length })}
    </button>
  {:else if updates}
    <span class="muted">{t("instance.upToDate")}</span>
  {:else}
    <button
      type="button"
      class="pill-button check"
      disabled={!list.canCheckUpdates}
      onclick={() => list.checkUpdates()}
    >
      <span class={{ hidden: list.checking || checkingFiles }}>{t("instance.checkUpdates")}</span>
      <span class={{ hidden: !list.checking && !checkingFiles }}>{t("instance.checking")}</span>
    </button>
  {/if}
</div>

{#if optifine?.error}
  <div class="toolbar" role="alert">
    <span class="error">{t("content.optifineCheckFailed")} {optifine.error}</span>
    <button class="pill-button" type="button" onclick={() => optifine?.check()}>
      {t("account.retry")}
    </button>
  </div>
{/if}

{#if list.watchFailed}
  <div class="toolbar" role="alert">
    <span class="error">{t("content.watchFailed")}</span>
    <button type="button" class="pill-button" onclick={() => watchAttempt++}>
      {t("account.retry")}
    </button>
  </div>
{/if}

{#if list.error}
  <div class="toolbar" role="alert">
    <span class="error">{list.error}</span>
    {#if list.readFailed}
      <button type="button" class="pill-button" onclick={() => list.load()}>
        {t("account.retry")}
      </button>
    {/if}
  </div>
{/if}

<ListSurface {pending}>
  {#if matches?.length}
    <ul
      class="rows reveal-rows"
      style:--row-step={`${ROW_STEP}px`}
      aria-busy={checkingFiles}
      onfocusin={rows.prepareNeighbours}
    >
      {#each contentGroups(matches, viewportHeight) as group, groupIndex (groupIndex)}
        {const deferred = $derived(groupIndex === 0 ? null : rows.defer())}
        {#if deferred && !deferred.ready && !group.some(hasWarning)}
          <li class="deferred" style:--count={group.length} {@attach deferred.observe}>
            {groupNames(group, checkingFiles)}
          </li>
        {:else}
          {#each group as file (file.sha1 + file.fileName)}
            {const name = $derived(file.title?.trim() || (checkingFiles ? "" : file.fileName))}
            {const hasIssues = $derived(hasWarning(file))}
            {const unfit = $derived(!file.enabled && file.fitsVersion === false)}
            {const update = $derived(list.updateVersion(file.fileName))}
            {const iconUrl = $derived(file.iconUrl)}
            <li class={["row-item", { disabled: !file.enabled, compact: !hasIssues }]}>
              <AddonIcon
                {name}
                {iconUrl}
                waiting={checkingFiles || (!!file.project && !list.allowIconRequests)}
                allowRequests={list.allowIconRequests}
              />
              <div class="row-info">
                {#if !name}
                  <span class="row-title" aria-hidden="true"
                    ><span class="placeholder name"></span></span
                  >
                {:else if file.project && list.canEdit}
                  <button
                    type="button"
                    class="row-title title"
                    onclick={() => list.show(file, "about")}
                  >
                    {name}
                  </button>
                {:else}
                  <span class="row-title">{name}</span>
                {/if}
                <span class="row-meta">
                  {#if file.versionNumber}
                    {file.versionNumber}
                  {:else if checkingFiles}
                    <span class="placeholder" aria-hidden="true"></span>
                  {:else}
                    {file.title ? file.fileName : sizes.format(file.size / 1000)}
                  {/if}
                  {#if update}
                    → <span class="update">{update}</span>
                  {/if}
                </span>
                {#if hasIssues}
                  <span class="issues">
                    {#if unfit}
                      <span class="issue requires">
                        {t("content.notForVersion", { version: gameVersion })}
                      </span>
                    {/if}
                    {#each file.issues as issue, index (index)}
                      {#if issue.kind === "requires"}
                        <button
                          type="button"
                          class="issue requires"
                          disabled={list.installingMissing || !list.canEdit}
                          onclick={() => list.installMissing([issue.project])}
                        >
                          {t("content.requiresInstall", { title: issue.title })}
                        </button>
                      {:else}
                        <span class="issue {issue.kind}"
                          >{t(`content.${issue.kind}`, { title: issue.title })}</span
                        >
                      {/if}
                    {/each}
                  </span>
                {/if}
              </div>
              <input
                class="switch"
                type="checkbox"
                disabled={!list.canEdit}
                checked={file.enabled}
                aria-label={`${t("instance.enabled")} · ${name || file.fileName}`}
                onchange={(event) => toggle(file, event.currentTarget)}
              >
              <button
                type="button"
                class="icon-button"
                disabled={!list.canEdit}
                aria-label={`${t("instances.actions")} · ${name || file.fileName}`}
                onclick={(event) => openMenu(file, event)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.more} /></svg>
              </button>
            </li>
          {/each}
        {/if}
      {/each}
    </ul>
  {:else if files && files.length === 0}
    <div class="empty-state">
      <h3>{t(`content.empty.${kind}`)}</h3>
      <p>{t("content.emptyHint")}</p>
    </div>
  {:else if matches?.length === 0}
    <div class="empty-state" role="status">
      <p>{t("instance.nothingFound")}</p>
    </div>
  {/if}
</ListSurface>

<ContextMenu items={menu} bind:position={list.menuAt} />

{#if list.removing}
  {const file = $derived(list.removing)}
  <ConfirmDialog
    bind:open={list.confirmingRemove}
    title={t("catalog.removeTitle", { name: file.title ?? file.fileName })}
    message={t("catalog.removeMessage", { file: file.fileName })}
    confirmLabel={t("catalog.remove")}
    onconfirm={() => list.remove(file)}
  />
{/if}

{#if list.enabling}
  {const file = $derived(list.enabling)}
  <ConfirmDialog
    bind:open={list.warning}
    title={t("content.enableAnyway.title", { name: file.title ?? file.fileName })}
    message={t(`content.enableAnyway.${kind}`, { version: gameVersion })}
    confirmLabel={t("content.enableAnyway.confirm")}
    onconfirm={() => list.setEnabled(file, true)}
  />
{/if}

{#if optifine}
  {const current = $derived(optifine)}
  <ConfirmDialog
    bind:open={current.clashing}
    title={t("content.optifineClashTitle")}
    message={t("content.optifineClash")}
    confirmLabel={t("content.optifineClashConfirm")}
    onconfirm={() => current.open()}
  />
{/if}

{#if details}
  <ProjectDialog
    bind:open={list.showingDetails}
    {instanceId}
    {kind}
    {world}
    project={details.project}
    fallbackTitle={details.file.title ?? details.file.fileName}
    installedFile={details.file.fileName}
    installedVersion={details.file.versionNumber}
    startOn={details.view}
    onchange={() => list.load()}
  />
{/if}

<style>
  .toolbar {
    flex-wrap: wrap;
  }

  .check {
    display: grid;
    place-items: center;
  }

  .check span {
    grid-area: 1 / 1;
  }

  .check .hidden {
    visibility: hidden;
  }

  .deferred {
    height: calc(var(--count) * var(--row-step) - 2px);
    padding-inline-start: 66px;
    overflow: hidden;
    font-weight: 650;
    white-space: pre;
    line-height: var(--row-step);
  }

  .row-item {
    transition:
      opacity 150ms var(--ease),
      background 150ms var(--ease);
  }

  /* The row minimum already includes padding. Only warnings need measuring offscreen. */
  .compact {
    content-visibility: auto;
    contain-intrinsic-block-size: auto 0px;
  }

  .placeholder {
    display: inline-block;
    width: 5em;
    max-width: 90%;
    height: 0.62em;
    margin-block: 0.23em;
    border-radius: 1em;
    background: color-mix(in srgb, var(--text-muted) 20%, transparent);
    vertical-align: middle;
  }

  .placeholder.name {
    width: 10em;
  }

  .row-item.disabled {
    opacity: 0.55;
  }

  .row-item :is(.switch, .icon-button) {
    transition:
      opacity 160ms var(--ease),
      background-color 160ms var(--ease);
  }

  .row-item :is(.switch, .icon-button):disabled {
    opacity: 0.5;
    cursor: default;
  }

  .title {
    width: fit-content;
    max-width: 100%;
    padding: 0;
    border: none;
    background: none;
    text-align: left;
    cursor: pointer;
    transition: color 140ms var(--ease);
  }

  .title:is(:hover, :focus-visible) {
    color: var(--accent-fg);
  }

  .update {
    color: var(--accent-fg);
    font-weight: 600;
  }

  .issues {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 4px;
  }

  .issue {
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
  }

  .issue.disabledDependency,
  .issue.requires {
    background: color-mix(in srgb, #e0a100 18%, transparent);
    color: #c98a00;
  }

  button.issue {
    border: 0;
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s ease;
  }

  button.issue:hover:not(:disabled) {
    background: color-mix(in srgb, #e0a100 30%, transparent);
  }

  .issue.conflictsWith,
  .issue.duplicate {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
  }

  .icon-button svg {
    stroke-width: 3;
  }

  .muted {
    color: var(--text-muted);
    font-size: 13px;
  }

  .error {
    color: var(--danger);
  }
</style>
