<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText } from "#lib/i18n/local-servers.ts";
  import { childPath, parentFolder, textFile } from "#lib/server-files.ts";
  import { ServerWorkspace, type WorkspaceOptions } from "#lib/state/server-workspace.svelte.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Dialog from "./Dialog.svelte";
  import ServerCodeEditor from "./ServerCodeEditor.svelte";
  import ServerFileTree from "./ServerFileTree.svelte";

  let props: WorkspaceOptions = $props();
  const workspace = new ServerWorkspace(() => props);
  const { session, drafts, browser } = workspace;
  const expanded = $derived(!!props.expanded);
  const file = $derived(workspace.file);
  const busy = $derived(workspace.busy);
  const readonly = $derived(workspace.readOnly);
  onMount(() => workspace.mount());
</script>

<section class={["workspace", { panel: !expanded, expanded }]}>
  {#if !expanded}
    <div class="heading">
      <h2>{t("workbench.title")}</h2>
      <button
        type="button"
        class="pill-button"
        disabled={busy || readonly || browser.loading || !!browser.error}
        onclick={() => workspace.beginCreate()}
      >
        {t("workbench.newFile")}
      </button>
    </div>
  {/if}
  <div class="columns">
    {#if expanded}
      <aside class="tree">
        <div class="tree-heading">
          <h2>{t("workbench.title")}</h2>
          <button
            type="button"
            class="pill-button"
            disabled={readonly || busy}
            onclick={() => workspace.beginCreate()}
          >
            {t("workbench.newFile")}
          </button>
        </div>
        <div class="branches">
          <ServerFileTree {workspace} folder="" />
        </div>
      </aside>
    {:else}
      <div class="browser">
        <div class="path">
          {#if workspace.folder}
            <button
              type="button"
              class="pill-button"
              disabled={busy}
              onclick={() => (workspace.folder = parentFolder(workspace.folder))}
            >
              ↑ {t("workbench.up")}
            </button>
          {/if}
          <code>/{workspace.folder}</code>
        </div>
        <ul aria-label={t("workbench.title")} aria-busy={browser.loading}>
          {#each browser.items as entry (entry.name)}
            {@const path = childPath(workspace.folder, entry.name)}
            <li>
              {#if entry.directory}
                <button type="button" disabled={busy} onclick={() => (workspace.folder = path)}>
                  {entry.name}/
                </button>
              {:else if textFile.test(entry.name)}
                <button
                  type="button"
                  disabled={busy}
                  aria-current={file?.path === path ? "true" : undefined}
                  onclick={() => workspace.openFile(path)}
                  ondblclick={() => workspace.openEditor(path, true)}
                >
                  {entry.name}{drafts.has(path) ? " •" : ""}
                </button>
              {:else}
                <span>{entry.name}</span>
              {/if}
            </li>
          {/each}
        </ul>
        {#if browser.error}
          <p class="error" role="alert">{browser.error}</p>
          <button type="button" class="pill-button" onclick={browser.reload}>
            {t("account.retry")}
          </button>
        {:else if !browser.items.length}
          <p class="hint">{browser.loading ? serverText("loading") : t("workbench.empty")}</p>
        {/if}
      </div>
    {/if}
    <div class="editing-area">
      {#if expanded && session.tabs.length}
        <nav class="file-tabs" aria-label={t("workbench.openFiles")}>
          {#each session.tabs as path (path)}
            <div class={["file-tab", { active: session.selected === path }]}>
              <button
                type="button"
                title={path}
                aria-current={session.selected === path ? "page" : undefined}
                disabled={busy}
                onclick={() => workspace.openFile(path)}
              >
                {path.split("/").at(-1)}{drafts.has(path) ? " •" : ""}
              </button>
              <button
                type="button"
                class="close-tab"
                aria-label={`${t("window.close")} ${path}`}
                disabled={busy || (readonly && drafts.has(path))}
                onclick={() => workspace.closeTab(path)}
              >
                ×
              </button>
            </div>
          {/each}
        </nav>
      {/if}
      {#if file}
        <div class="editor">
          <div class="file-heading">
            <code>{file.path}</code>
            {#if !expanded || !props.detached}
              <button
                type="button"
                class="pill-button"
                disabled={busy}
                onclick={() => file && workspace.openEditor(file.path, expanded)}
              >
                {t(expanded ? "workbench.openWindow" : "workbench.openEditor")}
              </button>
            {/if}
          </div>
          {#key file.path}
            <ServerCodeEditor
              path={file.path}
              value={file.text}
              readonly={readonly || busy}
              label={`${t("workbench.content")} — ${file.path}`}
              onedit={(text) => workspace.edit(text)}
              onsave={() => workspace.saveFile()}
            />
          {/key}
          <div class="buttons">
            <button
              type="button"
              class="pill-button primary"
              disabled={!workspace.dirty || busy || readonly}
              onclick={() => workspace.saveFile()}
            >
              {t("edit.save")}
            </button>
            {#if workspace.dirty}
              <span class="hint">{t("workbench.dirty")}</span>
              <button
                type="button"
                class="pill-button"
                disabled={busy || readonly}
                onclick={() => workspace.discard()}
              >
                {t("workbench.discard")}
              </button>
            {/if}
          </div>
        </div>
      {:else if expanded && !workspace.error}
        <p class="empty-editor">{t("workbench.pickFile")}</p>
      {/if}
    </div>
  </div>
  {#if !expanded}
    <div class="buttons archives">
      <button
        type="button"
        class="pill-button"
        disabled={busy || props.running}
        onclick={() => workspace.exportZip()}
      >
        {t("workbench.exportZip")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy || props.running}
        onclick={() => workspace.importZip(false)}
      >
        {t("workbench.importZip")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy || props.running}
        onclick={() => workspace.resetWorld()}
      >
        {t("workbench.reset")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy || props.running}
        onclick={() => workspace.importZip(true)}
      >
        {t("workbench.restore")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy}
        onclick={() => workspace.openBackups()}
      >
        {t("workbench.backups")}
      </button>
    </div>
  {/if}
  {#if props.running}
    <p class="hint">{t("workbench.stop")}</p>
  {/if}
  {#if !expanded && drafts.size}
    <p class="hint">{t("workbench.exportHint")}</p>
  {/if}
  {#if session.failed}
    <p class="error" role="alert">{t("workbench.draftError")}</p>
  {/if}
  {#if workspace.error}
    <p role="alert" class="error">{workspace.error}</p>
  {/if}
  <p role="status">{busy ? serverText("busy") : workspace.status ? t(workspace.status) : ""}</p>
</section>

<Dialog
  bind:open={workspace.creating}
  title={t("workbench.newFile")}
  onsubmit={() => workspace.createFile()}
>
  <label class="form-field"
    >{t("workbench.fileName")}
    <input bind:value={workspace.name} required placeholder="settings.yml" autocomplete="off">
  </label>
  {#if workspace.nameError}
    <p class="error" role="alert">{workspace.nameError}</p>
  {/if}
  {#snippet actions()}
    <button type="button" onclick={() => (workspace.creating = false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={props.running || !workspace.name.trim()}>
      {t("workbench.newFile")}
    </button>
  {/snippet}
</Dialog>
{#if workspace.pending}
  {@const action = workspace.pending.action}
  <ConfirmDialog
    bind:open={workspace.confirming}
    title={t(workspace.pending.label)}
    message={workspace.pending.message}
    confirmLabel={t(workspace.pending.label)}
    onconfirm={() => workspace.confirm(action)}
  />
{/if}

<style>
  .workspace {
    container-type: inline-size;
    padding: 18px 20px;
    gap: 12px;
  }
  .heading,
  .buttons,
  .path {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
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
  }
  .hint,
  [role="status"] {
    font-size: 13px;
    color: var(--text-muted);
  }
  [role="status"]:empty {
    display: none;
  }
  .columns {
    display: grid;
    gap: 16px;
  }
  .columns:has(.editor) {
    grid-template-columns: minmax(150px, 1fr) minmax(0, 2fr);
  }
  .browser,
  .editor {
    display: grid;
    gap: 8px;
    min-width: 0;
    align-content: start;
  }
  .path {
    min-height: 30px;
  }
  code {
    font-family: ui-monospace, Consolas, monospace;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  ul {
    display: grid;
    gap: 2px;
    max-height: 260px;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 4px;
  }
  li > * {
    display: block;
    width: 100%;
    padding: 5px 8px;
    text-align: left;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  li button {
    background: var(--field);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
  }
  .file-tab button {
    padding: 8px;
    border: 0;
    background: transparent;
    color: var(--text);
    white-space: nowrap;
  }
  li button:hover,
  li button:focus-visible {
    background: var(--surface-hover);
  }
  li button[aria-current] {
    border-color: var(--accent);
  }
  li span {
    color: var(--text-muted);
  }
  .archives {
    border-top: 1px solid var(--border);
    padding-top: 12px;
  }
  .error {
    color: var(--danger);
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  @container (max-width: 540px) {
    .columns:has(.editor) {
      grid-template-columns: minmax(0, 1fr);
    }
    ul {
      max-height: 160px;
    }
  }

  .editing-area {
    min-width: 0;
  }
  .file-heading,
  .tree-heading {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }
  .expanded {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    padding: 0;
    gap: 0;
    background: var(--surface-solid);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }
  .expanded .columns,
  .expanded .columns:has(.editor) {
    flex: 1;
    min-height: 0;
    gap: 0;
    grid-template-columns: clamp(170px, 24%, 275px) minmax(0, 1fr);
  }
  .tree,
  .expanded .editing-area,
  .expanded .editor {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .workspace:not(.expanded) .editing-area:empty {
    display: none;
  }
  .tree {
    border-right: 1px solid var(--border);
  }
  .tree-heading {
    padding: 8px 10px;
    min-height: 42px;
    border-bottom: 1px solid var(--border);
  }
  .tree-heading h2 {
    font-size: 13px;
  }
  .tree-heading .pill-button,
  .file-heading .pill-button {
    min-height: 24px;
    padding: 3px 8px;
    font-size: 12px;
  }
  .branches {
    padding: 6px;
    overflow: auto;
  }
  .file-tabs {
    flex: none;
    display: flex;
    overflow-x: auto;
    min-width: 0;
    border-bottom: 1px solid var(--border);
  }
  .file-tab {
    display: flex;
    flex: none;
    align-items: center;
    border-right: 1px solid var(--border);
    border-top: 2px solid transparent;
  }
  .file-tab.active {
    border-top-color: var(--accent);
    background: var(--field);
  }
  .file-tab .close-tab {
    font-size: 18px;
    padding: 2px 6px;
    color: var(--text-muted);
  }
  .expanded .editor {
    flex: 1;
    gap: 0;
  }
  .expanded .file-heading,
  .expanded .buttons {
    flex: none;
    padding: 6px 12px;
  }
  .expanded .editor :global(.code),
  .expanded .editor :global(textarea:not([hidden])) {
    flex: 1;
    min-height: 0;
    border: 0;
    border-radius: 0;
  }
  .expanded .editor :global(.cm-editor) {
    height: 100%;
    max-height: none;
  }
  .expanded .editor :global(textarea) {
    resize: none;
  }
  .empty-editor {
    margin: auto;
    padding: 16px;
    color: var(--text-muted);
    font-size: 14px;
  }
  .expanded > p {
    padding: 6px 12px;
  }
</style>
