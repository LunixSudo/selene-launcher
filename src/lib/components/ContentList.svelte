<script lang="ts">
  import type { ContentKind, InstalledFile, ProjectRef } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { notify } from "#lib/notify.ts";
  import { settle } from "#lib/settle.ts";
  import { InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { Optifine } from "#lib/state/optifine.svelte.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenu, { closedJustNowBy, type MenuItem } from "./ContextMenu.svelte";
  import ProjectDialog from "./ProjectDialog.svelte";

  let {
    instanceId,
    kind,
    world = null,
    refresh,
  }: { instanceId: string; kind: ContentKind; world?: string | null; refresh: number } = $props();

  const list = $derived(new InstalledContent(instanceId, kind, world));
  const files = $derived(list.files);
  const updates = $derived(list.updates);
  const details = $derived(list.details);

  const instance = $derived(library.instances.find((entry) => entry.id === instanceId));
  const gameVersion = $derived(instance?.version ?? "");
  const forgeVersion = $derived(
    kind === "mod" && instance?.loader?.loader === "forge" ? gameVersion : null,
  );
  const optifine = $derived(forgeVersion ? new Optifine(list) : null);

  $effect(() => optifine?.connect());
  $effect(() => optifine?.filesChanged(files));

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
      disabled={optifine.opening}
      onclick={() => optifine?.requestOpen()}
    >
      {optifine.downloadFailed ? t("content.optifineFailed") : t("content.optifine")}
    </button>
  {/if}
  {#if missing.length > 0}
    <button
      type="button"
      class="pill-button"
      disabled={list.installingMissing}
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
      class="pill-button"
      disabled={!list.canCheckUpdates}
      onclick={() => list.checkUpdates()}
    >
      {list.checking ? t("instance.checking") : t("instance.checkUpdates")}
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
  <p class="error" role="alert">{list.error}</p>
{/if}

{#if files && files.length === 0}
  <div class="empty-state">
    <h3>{t(`content.empty.${kind}`)}</h3>
    <p>{t("content.emptyHint")}</p>
  </div>
{:else if files}
  <ul class="rows" {@attach settle}>
    {#each files as file (file.fileName)}
      {@const update = updates?.find((entry) => entry.fileName === file.fileName)}
      <li class={["row-item", { disabled: !file.enabled }]}>
        {#if file.iconUrl}
          <img class="row-icon" src={file.iconUrl} alt="" loading="lazy">
        {:else}
          {@const name = (file.title ?? file.fileName).trim()}
          <span class="row-icon letter" style:background={letterColor(name)} aria-hidden="true">
            {name.charAt(0).toUpperCase()}
          </span>
        {/if}
        <div class="row-info">
          {#if file.project}
            <button type="button" class="row-title title" onclick={() => list.show(file, "about")}>
              {file.title ?? file.fileName}
            </button>
          {:else}
            <span class="row-title">{file.title ?? file.fileName}</span>
          {/if}
          <span class="row-meta">
            {file.versionNumber ?? file.fileName}
            {#if update}
              → <span class="update">{update.to}</span>
            {/if}
          </span>
          {#if file.issues.length > 0 || (!file.enabled && file.fitsVersion === false)}
            <span class="issues">
              {#if !file.enabled && file.fitsVersion === false}
                <span class="issue requires">
                  {t("content.notForVersion", { version: gameVersion })}
                </span>
              {/if}
              {#each file.issues as issue, index (index)}
                {#if issue.kind === "requires"}
                  <button
                    type="button"
                    class="issue requires"
                    disabled={list.installingMissing}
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
          checked={file.enabled}
          aria-label={t("instance.enabled")}
          onchange={(event) => toggle(file, event.currentTarget)}
        >
        <button
          type="button"
          class="icon-button"
          aria-label={t("instances.actions")}
          onclick={(event) => openMenu(file, event)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.more} /></svg>
        </button>
      </li>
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
  .row-item {
    transition:
      opacity 150ms var(--ease),
      background 150ms var(--ease);
  }

  .letter {
    display: grid;
    place-items: center;
    color: #ffffff;
    font-size: 16px;
    font-weight: 800;
  }

  .row-item.disabled {
    opacity: 0.55;
  }

  .title {
    width: fit-content;
    max-width: 100%;
    padding: 0;
    border: none;
    background: none;
    text-align: left;
    cursor: pointer;
  }

  .title:hover {
    color: var(--accent);
  }

  .update {
    color: var(--accent);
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
