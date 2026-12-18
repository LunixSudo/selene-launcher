<script lang="ts">
  import { addonIcon } from "#lib/addon-icon.ts";
  import type { InstalledFile, ProjectRef } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { notify } from "#lib/notify.ts";
  import {
    ContentRows,
    contentGroups,
    groupNames,
    hasWarning,
  } from "#lib/state/content-row.svelte.ts";
  import type { InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { Optifine } from "#lib/state/optifine.svelte.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenu, { closedJustNowBy, type MenuItem } from "./ContextMenu.svelte";
  import ProjectDialog from "./ProjectDialog.svelte";

  let { list, refresh }: { list: InstalledContent; refresh: number } = $props();

  const { instanceId, kind, world } = $derived(list);
  const rows = new ContentRows();
  const files = $derived(list.visibleFiles);
  const checkingFiles = $derived(!list.canEdit && !list.readFailed);
  const sizes = $derived(
    new Intl.NumberFormat(locale(), {
      style: "unit",
      unit: "kilobyte",
      maximumFractionDigits: 0,
    }),
  );
  const updates = $derived(list.updates);
  const details = $derived(list.details);

  const instance = $derived(library.instances.find((entry) => entry.id === instanceId));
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
  $effect(() => list.sync(Boolean(library.tasks[instanceId]), refresh));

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
      const name = library.instances.find((entry) => entry.id === current.instanceId)?.name ?? "";
      void notify(t("notify.modsUpdated"), t("notify.modsUpdatedBody", { name, count }));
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
  /** Calm colours for the first letter of add-ons that bring no icon. */
  const LETTER_COLORS = [
    "#3f7d5a",
    "#4a6fb5",
    "#6b4fc4",
    "#a8813c",
    "#b5503e",
    "#4f5368",
    "#b8475e",
    "#2f8a8a",
  ];

  function letterColor(name: string): string {
    let value = 0;
    for (const char of name) {
      value = (value * 31 + char.charCodeAt(0)) >>> 0;
    }
    return LETTER_COLORS[value % LETTER_COLORS.length];
  }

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
        action: () => current.remove(file),
      },
    ];
  });
</script>

<div class="toolbar">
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
    <button type="button" class="pill-button primary" disabled={list.updating} onclick={updateAll}>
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
      <span class:hidden={list.checking || checkingFiles}>{t("instance.checkUpdates")}</span>
      <span class:hidden={!list.checking && !checkingFiles}>{t("instance.checking")}</span>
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

{#if !files && checkingFiles}
  <div class="rows pending" aria-hidden="true">
    {#each [8, 12, 10] as width (width)}
      <div class="row-item">
        <span class="row-icon"></span>
        <div class="row-info">
          <span class="placeholder" style:width={`${width}em`}></span>
          <span class="placeholder"></span>
        </div>
      </div>
    {/each}
  </div>
{:else if files && files.length === 0}
  <div class="empty-state">
    <h3>{t(`content.empty.${kind}`)}</h3>
    <p>{t("content.emptyHint")}</p>
  </div>
{:else if files}
  <ul class="rows" aria-busy={checkingFiles} onfocusin={rows.prepareNeighbours}>
    {#each contentGroups(files) as group, groupIndex (groupIndex)}
      {@const deferred = rows.defer(groupIndex)}
      {#if deferred && !deferred.ready && !group.some(hasWarning)}
        <li class="deferred" style:--count={group.length} {@attach deferred.observe}>
          {groupNames(group, checkingFiles)}
        </li>
      {:else}
        {#each group as file (file.sha1 + file.fileName)}
          {@const name = file.title?.trim() || (checkingFiles ? "" : file.fileName)}
          {@const hasIssues = hasWarning(file)}
          {@const unfit = !file.enabled && file.fitsVersion === false}
          {@const update = list.updateVersion(file.fileName)}
          {@const iconUrl = file.iconUrl}
          <li class={["row-item", { disabled: !file.enabled, compact: !hasIssues }]}>
            <span
              class={[
                "row-icon letter",
                {
                  waiting: !iconUrl && (checkingFiles || (file.project && !list.allowIconRequests)),
                },
              ]}
              style:--tint={name ? letterColor(name) : "var(--field)"}
              aria-hidden="true"
            >
              {name.charAt(0).toUpperCase()}
              {#if iconUrl}
                <img
                  alt=""
                  referrerpolicy="no-referrer"
                  onerror={(event) => event.currentTarget.setAttribute("hidden", "")}
                  {@attach addonIcon(iconUrl, list.allowIconRequests)}
                >
              {/if}
            </span>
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
              aria-label={t("instance.enabled")}
              onchange={(event) => toggle(file, event.currentTarget)}
            >
            <button
              type="button"
              class="icon-button"
              disabled={!list.canEdit}
              aria-label={t("instances.actions")}
              onclick={(event) => openMenu(file, event)}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.more} /></svg>
            </button>
          </li>
        {/each}
      {/if}
    {/each}
  </ul>
{/if}

<ContextMenu items={menu} bind:position={list.menuAt} />

{#if list.enabling}
  {@const file = list.enabling}
  <ConfirmDialog
    bind:open={list.warning}
    title={t("content.enableAnyway.title", { name: file.title ?? file.fileName })}
    message={t(`content.enableAnyway.${kind}`, { version: gameVersion })}
    confirmLabel={t("content.enableAnyway.confirm")}
    onconfirm={() => list.setEnabled(file, true)}
  />
{/if}

{#if optifine}
  {@const current = optifine}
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
    /* Each pending line takes the same space as a 56px row and its 2px gap. */
    height: calc(var(--count) * 58px - 2px);
    padding-inline-start: 66px;
    overflow: hidden;
    font-weight: 650;
    white-space: pre;
    line-height: 58px;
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

  :global(:root[data-motion="on"]) :is(ul.rows, .empty-state) {
    animation: folder-in 210ms var(--ease);
  }

  @keyframes folder-in {
    from {
      opacity: 0.16;
      transform: translateY(4px);
    }
  }

  .pending {
    animation: reveal 150ms 120ms var(--ease) backwards;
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

  .letter {
    position: relative;
    display: grid;
    place-items: center;
    background: var(--tint);
    color: white;
    font-size: 16px;
    font-weight: 800;
    transition:
      background-color 160ms var(--ease),
      color 160ms var(--ease);
  }

  .letter.waiting,
  .letter:has(> img:not([hidden])) {
    background: var(--field);
    color: transparent;
  }

  .letter:has(> :global(img[src]:not([hidden]))) {
    background: transparent;
  }

  .letter img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
    opacity: 0;
    transition: opacity 180ms var(--ease);
  }

  .letter > :global(img[src]) {
    opacity: 1;
  }

  @keyframes reveal {
    from {
      opacity: 0;
    }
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
