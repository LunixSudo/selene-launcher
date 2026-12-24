<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { editorText } from "#lib/i18n/editor.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { serverText } from "#lib/i18n/local-servers.ts";
  import { engines } from "#lib/local-servers.ts";
  import { parentFolder } from "#lib/server-files.ts";
  import { ServerWorkspace, type WorkspaceOptions } from "#lib/state/server-workspace.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Dialog from "./Dialog.svelte";
  import EditorIcon, { fileIcon } from "./EditorIcon.svelte";
  import EditorPicker from "./EditorPicker.svelte";
  import ServerCodeEditor from "./ServerCodeEditor.svelte";
  import ServerFileTree from "./ServerFileTree.svelte";
  import TrashButton from "./TrashButton.svelte";

  let props: WorkspaceOptions = $props();
  const workspace = new ServerWorkspace(() => props);
  const { session, drafts, picker } = workspace;
  const expanded = $derived(!!props.expanded);
  const date = $derived(
    new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeStyle: "medium" }),
  );
  $effect(() => {
    if (props.worlds) void workspace.loadCopies();
  });
  const file = $derived(workspace.file);
  const path = $derived(file?.path);
  const tab = $derived(path ? workspace.tabView(path) : undefined);
  const busy = $derived(workspace.busy);
  const readonly = $derived(workspace.readOnly);
  const saved = $derived(workspace.status === "workbench.saved");
  onMount(() => workspace.mount());

  function reveal(node: HTMLElement) {
    node.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
</script>

<svelte:window onkeydown={workspace.shortcut} onkeydowncapture={workspace.quickOpen} />

{#if picker.visible}
  <EditorPicker
    files
    label={editorText().openFile}
    choices={picker.choices}
    select={workspace.openPicked}
    dismiss={picker.close}
    loading={picker.loading}
    limited={picker.limited}
    error={picker.error}
    retry={picker.open}
  />
{/if}

{#snippet quickOpen()}
  <button
    type="button"
    class="action quick-open"
    aria-label={editorText().openFile}
    title={`${editorText().openFile} (Ctrl+P)`}
    aria-keyshortcuts="Control+P"
    disabled={busy}
    onclick={picker.open}
  >
    <EditorIcon name="find" />
    {#if expanded}
      <kbd>Ctrl P</kbd>
    {/if}
  </button>
{/snippet}

{#snippet fileActions()}
  {#if !expanded}
    {@render quickOpen()}
  {/if}
  <button
    type="button"
    class="action"
    aria-label={editorText().refresh}
    title={editorText().refresh}
    disabled={busy || workspace.loadingFile}
    onclick={() => workspace.refresh()}
  >
    <EditorIcon name="refresh" />
  </button>
  <button
    type="button"
    class={expanded ? "action" : "pill-button new"}
    aria-label={t("workbench.newFile")}
    title={expanded ? `${t("workbench.newFile")} (Ctrl+N)` : undefined}
    disabled={busy || readonly || workspace.validating}
    onclick={() => workspace.beginCreate()}
  >
    <EditorIcon name="add" />
    {#if !expanded}
      {t("workbench.newFile")}
    {/if}
  </button>
{/snippet}

<section class={["workspace", { panel: !expanded, expanded }]}>
  {#if props.worlds}
    <div class="heading">
      <h2>{serverText("worldPanel")}</h2>
      <button
        type="button"
        class="pill-button"
        disabled={busy || readonly}
        onclick={() => workspace.exportZip()}
      >
        {t("workbench.exportZip")}
      </button>
    </div>
    <p class="hint">{serverText("worldHint")}</p>
    <div class="world-actions">
      <button
        type="button"
        class="pill-button"
        disabled={busy || readonly}
        onclick={() => workspace.importZip(true)}
      >
        {t("workbench.restore")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy || readonly}
        onclick={() => workspace.importZip(false)}
      >
        {t("workbench.importZip")}
      </button>
      <button
        type="button"
        class="pill-button reset"
        disabled={busy || readonly}
        onclick={() => workspace.resetWorld()}
      >
        {t("workbench.reset")}
      </button>
    </div>
    <div class="heading history">
      <h2>{t("workbench.backups")}</h2>
      <button
        type="button"
        class="pill-button"
        aria-busy={workspace.copying}
        disabled={busy || readonly || workspace.readingCopies}
        onclick={() => workspace.createCopy()}
      >
        {workspace.copying ? serverText("busy") : t("workbench.createBackup")}
      </button>
      <button
        type="button"
        class="pill-button"
        disabled={busy}
        onclick={() => workspace.openBackups()}
      >
        {serverText("open")}
      </button>
    </div>
    {#if workspace.copyError}
      <p class="error" role="alert">{workspace.copyError}</p>
      <button type="button" class="pill-button" onclick={() => workspace.loadCopies()}>
        {t("account.retry")}
      </button>
    {:else if workspace.readingCopies && workspace.copies.length === 0}
      <p class="hint" role="status">{serverText("loading")}</p>
    {:else}
      {#each workspace.copies as copy (copy.id)}
        {const created = $derived(
          copy.timestamp > 0 && copy.timestamp <= 8_640_000_000_000
            ? date.format(copy.timestamp * 1000)
            : "—",
        )}
        {#if copy.engine === null}
          <div class="world-actions snapshot unavailable reveal">
            <strong>{t("workbench.backupUnavailable")}</strong>
            <time>{created}</time>
            <span>{copy.id}</span>
          </div>
        {:else}
          {const name = $derived(`${engines[copy.engine]} ${copy.version} · ${created}`)}
          <div class="world-actions snapshot reveal">
            <strong>{engines[copy.engine]} {copy.version}</strong>
            <time title={copy.id}>{created}</time>
            {#if copy.manual}
              <span class="manual">{t("workbench.manualBackup")}</span>
            {/if}
            <button
              type="button"
              class="pill-button"
              disabled={busy || readonly || workspace.readingCopies}
              onclick={() => workspace.askRestoreCopy(copy, name)}
            >
              {serverText("restoreCopy")}
            </button>
            <TrashButton
              label={`${t("workbench.deleteBackup")} · ${name}`}
              disabled={busy || readonly || workspace.readingCopies}
              onclick={() => workspace.askDeleteCopy(copy, name)}
            />
          </div>
        {/if}
      {:else}
        <p class="hint reveal">{serverText("noCopies")}</p>
      {/each}
    {/if}
  {:else}
    {#if !expanded}
      <div class="heading">
        <h2>{t("workbench.title")}</h2>
        {@render fileActions()}
      </div>
    {/if}
    <div
      class={[
        "columns",
        {
          split: !expanded && (!!file || workspace.loadingFile),
          hiddenTree: expanded && !workspace.showTree,
        },
      ]}
    >
      {#if !expanded || workspace.showTree}
        <aside class="tree reveal" out:fade={{ duration: motionEnabled() ? 200 : 0 }}>
          {#if expanded}
            <div class="tree-heading">
              <h2>{t("workbench.title")}</h2>
              {@render fileActions()}
            </div>
          {:else if workspace.folder}
            <div class="path">
              <button
                type="button"
                class="action"
                disabled={busy}
                title={t("workbench.up")}
                aria-label={t("workbench.up")}
                onclick={() => (workspace.folder = parentFolder(workspace.folder))}
              >
                <EditorIcon name="up" />
              </button>
              <code class="trail" dir="rtl" {@attach overflowTooltip(workspace.folder)}
                ><bdi dir="ltr">/{workspace.folder}</bdi></code
              >
            </div>
          {/if}
          <div class="branches" data-file-list>
            <ServerFileTree
              {workspace}
              folder={expanded ? "" : workspace.folder}
              flat={!expanded}
            />
          </div>
        </aside>
      {/if}
      {#if expanded || file || workspace.loadingFile}
        <div class="editing-area reveal">
          {#if expanded}
            <div class="tab-row">
              <button
                type="button"
                class="action sidebar"
                aria-expanded={workspace.showTree}
                aria-label={t("workbench.title")}
                title={`${t("workbench.title")} (Ctrl+B)`}
                onclick={() => (workspace.showTree = !workspace.showTree)}
              >
                <EditorIcon name="tree" size={17} />
              </button>
              <nav class="file-tabs" aria-label={t("workbench.openFiles")}>
                {#each session.tabs as item (item)}
                  {const active = $derived(session.selected === item)}
                  <div class={["file-tab", { active }]} {@attach active ? reveal : undefined}>
                    <button
                      type="button"
                      class="select-tab"
                      {@attach item.includes("/") ? tooltip(item) : overflowTooltip(item)}
                      aria-current={active ? "page" : undefined}
                      disabled={busy}
                      onclick={() => workspace.openFile(item)}
                    >
                      <EditorIcon name={fileIcon(item)} size={15} />
                      <span class="filename">{item.split("/").at(-1)}</span>
                      {#if drafts.has(item)}
                        <span class="dot"><span class="sr-only">{t("workbench.dirty")}</span></span>
                      {/if}
                    </button>
                    <button
                      type="button"
                      class="action close-tab"
                      aria-label={`${t("window.close")} ${item}`}
                      title={t("window.close") + (active ? " (Ctrl+W)" : "")}
                      disabled={busy || (readonly && drafts.has(item))}
                      onclick={() => workspace.closeTab(item)}
                    >
                      <EditorIcon name="close" size={15} />
                    </button>
                  </div>
                {/each}
              </nav>
              {@render quickOpen()}
            </div>
          {/if}

          {#if file}
            <div class="file-heading reveal">
              {#if workspace.dirty}
                <span class="dot" title={t("workbench.dirty")}
                  ><span class="sr-only">{t("workbench.dirty")}</span></span
                >
              {/if}
              <code class="trail" dir="rtl" {@attach overflowTooltip(file.path)}>
                <bdi dir="ltr">
                  {#each file.path.split("/") as part, index (index)}
                    {#if index}
                      <EditorIcon name="chevron" size={12} />
                    {/if}
                    <span>{part}</span>
                  {/each}
                </bdi>
              </code>
              {#if !expanded || !props.detached}
                {const open = $derived(
                  t(expanded ? "workbench.openWindow" : "workbench.openEditor"),
                )}
                <button
                  type="button"
                  class="action open"
                  aria-label={open}
                  {@attach overflowTooltip(open, "span")}
                  disabled={busy}
                  onclick={() => file && workspace.openEditor(file.path, expanded)}
                >
                  <EditorIcon name={expanded ? "detach" : "editor"} />
                  <span>{open}</span>
                </button>
              {/if}
              {#if workspace.dirty}
                <button
                  type="button"
                  class="action"
                  disabled={busy || readonly}
                  aria-label={t("workbench.discard")}
                  title={t("workbench.discard")}
                  onclick={() => workspace.discard()}
                >
                  <EditorIcon name="discard" />
                </button>
              {/if}
              <button
                type="button"
                class={["save", { saved }]}
                aria-label={t("edit.save")}
                title={`${t("edit.save")} (Ctrl+S)`}
                disabled={!workspace.dirty || busy || readonly}
                onclick={() => workspace.saveFile()}
              >
                <EditorIcon name={saved ? "saved" : "save"} size={15} />
                <span>{t(saved ? "workbench.saved" : "edit.save")}</span>
              </button>
            </div>
            {#key file.path}
              <ServerCodeEditor
                serverId={props.id}
                version={props.version}
                path={file.path}
                value={file.text}
                readonly={readonly || busy}
                {tab}
                {expanded}
                eol={workspace.eol}
                label={`${t("workbench.content")} — ${file.path}`}
                onedit={(text) => workspace.edit(text)}
                onsave={() => workspace.saveFile()}
              />
            {/key}
          {:else if workspace.loadingFile}
            <p class="empty-editor" role="status">{serverText("loading")}</p>
          {:else if expanded}
            <div class="empty-editor reveal">
              {#if workspace.error && session.selected}
                <button
                  type="button"
                  class="pill-button"
                  onclick={() => workspace.openFile(session.selected)}
                >
                  {t("account.retry")}
                </button>
              {:else}
                <EditorIcon name="editor" size={30} />
                {#if workspace.showTree}
                  <p>{t("workbench.pickFile")}</p>
                {:else}
                  <button
                    type="button"
                    class="pill-button"
                    onclick={() => (workspace.showTree = true)}
                  >
                    {t("workbench.title")}
                  </button>
                {/if}
                <button
                  type="button"
                  class="action"
                  disabled={busy || readonly}
                  onclick={() => workspace.beginCreate()}
                >
                  <EditorIcon name="add" />{t("workbench.newFile")}
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if props.running}
    <p class="hint">{t("workbench.stop")}</p>
  {/if}
  {#if session.failed}
    <p class="error" role="alert">{t("workbench.draftError")}</p>
  {/if}
  {#if workspace.error && !workspace.confirming}
    <p role="alert" class="error">{workspace.error}</p>
  {/if}
  <p role="status" class={saved || (busy && !!file) ? "sr-only" : "hint"}>
    {busy ? serverText("busy") : workspace.status ? t(workspace.status) : ""}
  </p>

  {#if props.worlds && drafts.size}
    <p class="hint">{t("workbench.exportHint")}</p>
  {/if}
</section>

<Dialog
  bind:open={workspace.creating}
  title={t("workbench.newFile")}
  onsubmit={() => workspace.createFile()}
>
  <label class="form-field">
    {t("workbench.fileName")}
    {#if workspace.folder}
      <code>/{workspace.folder}/</code>
    {/if}
    <input
      bind:value={workspace.name}
      disabled={workspace.validating}
      required
      placeholder="settings.yml"
      autocomplete="off"
    >
  </label>
  {#if workspace.nameError}
    <p class="error" role="alert">{workspace.nameError}</p>
  {/if}
  {#snippet actions()}
    <button type="button" onclick={() => (workspace.creating = false)}>{t("create.cancel")}</button>
    <button
      type="submit"
      class="primary"
      disabled={readonly || workspace.validating || !workspace.name.trim()}
    >
      {t("workbench.newFile")}
    </button>
  {/snippet}
</Dialog>
{#if workspace.pending}
  {const action = $derived(workspace.pending.action)}
  <ConfirmDialog
    bind:open={workspace.confirming}
    title={workspace.pending.label}
    message={workspace.pending.message}
    confirmLabel={workspace.pending.label}
    onconfirm={() => workspace.confirm(action)}
  />
{/if}

<style>
  .world-actions {
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }
  .world-actions .reset {
    color: var(--danger-text);
    margin-inline-start: auto;
  }
  .manual {
    font-size: 12px;
    color: var(--text-muted);
  }
  .heading.history {
    flex-wrap: wrap;
    gap: 8px;
    border-block-start: 1px solid var(--border);
    margin-top: 4px;
    padding-top: 14px;
  }
  .snapshot.unavailable {
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .snapshot time {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    margin-inline-end: auto;
  }
  .workspace {
    container: workspace / inline-size;
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    padding: 16px 18px;
    gap: 12px;
  }
  .heading,
  .tree-heading,
  .file-heading,
  .path,
  .tab-row {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    flex: 1;
    font: var(--display-weight) 17px / 1.2 var(--font-display);
  }
  .history h2 {
    min-width: max-content;
  }
  .hint,
  .error {
    font-size: 13px;
    color: var(--text-muted);
  }
  .hint:empty {
    display: none;
  }
  .error {
    color: var(--danger-text);
    overflow-wrap: anywhere;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }
  .columns.split {
    grid-template-columns: clamp(155px, 30%, 260px) minmax(0, 1fr);
  }
  .tree,
  .editing-area {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .path {
    padding-bottom: 4px;
  }
  code,
  .filename {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  code {
    flex: 1;
    font:
      12px / 1.4 "Cascadia Mono",
      Consolas,
      monospace;
    color: var(--text-2);
  }
  .trail {
    text-align: end;
  }
  .trail span {
    vertical-align: middle;
  }
  .trail span:not(:last-child) {
    display: inline-block;
  }
  .trail span:last-child {
    color: var(--text);
  }
  .trail :global(svg) {
    margin-inline: 5px;
    vertical-align: middle;
  }
  .branches {
    min-height: 0;
    overflow: auto;
    max-height: 260px;
    padding: 4px;
  }
  .split .branches {
    max-height: clamp(240px, 42vh, 420px);
  }
  .editing-area {
    container: editing / inline-size;
  }
  .file-heading {
    flex: none;
    min-height: 38px;
    padding-bottom: 6px;
  }
  .action,
  .save,
  .new,
  .select-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 28px;
    padding: 4px 8px;
    border: 0;
    border-radius: 7px;
    outline-offset: -2px;
    background: transparent;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
  }
  .action {
    flex: none;
    padding: 4px 6px;
  }
  .action:hover:enabled {
    color: var(--text);
    background: var(--field);
  }
  .new {
    padding: 5px 10px;
    background: var(--field);
    border-radius: var(--radius-sm);
  }
  button:disabled {
    opacity: 0.55;
  }
  .new:hover:enabled {
    background: var(--surface-hover);
    color: var(--text);
  }
  .save {
    flex: none;
    padding-inline: 10px;
    background: var(--accent);
    color: var(--accent-text);
  }
  .save:disabled {
    background: var(--field);
    color: var(--text-muted);
    opacity: 1;
  }
  .save.saved {
    background: transparent;
    color: var(--ok);
  }
  .save:hover:enabled:not(.saved) {
    background: var(--accent-hover);
  }

  .expanded {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 0;
    gap: 0;
    background: var(--surface-solid);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .expanded .columns {
    flex: 1;
    min-height: 0;
    gap: 0;
    grid-template-columns: clamp(178px, 24%, 290px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    transition:
      grid-template-columns 250ms cubic-bezier(0.37, 0, 0.63, 1),
      grid-template-rows 250ms cubic-bezier(0.37, 0, 0.63, 1);
  }
  .expanded .hiddenTree {
    grid-template-columns: 0px minmax(0, 1fr);
  }
  .expanded .editing-area {
    grid-column: 2;
  }
  .expanded .tree {
    overflow: clip;
    border-right: 1px solid var(--border);
    background: color-mix(in srgb, var(--background) 48%, var(--surface-solid));
  }
  .tree-heading,
  .tab-row {
    flex: none;
    min-height: 39px;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid var(--border);
  }
  .tree-heading h2 {
    font-size: 13px;
    font-weight: 800;
    overflow-wrap: anywhere;
  }
  .expanded .branches {
    max-height: none;
    padding: 6px;
  }
  .expanded .tree > * {
    min-width: clamp(178px, 24cqw, 290px);
  }
  .tab-row {
    padding: 0 0 0 5px;
  }
  .quick-open kbd {
    color: var(--text-2);
    font: 650 11px var(--font-sans);
  }
  .tab-row .quick-open {
    margin-inline-end: 6px;
  }
  .sidebar {
    color: var(--text-muted);
  }
  .file-tabs {
    display: flex;
    flex: 1;
    overflow-x: auto;
    scrollbar-width: thin;
    min-width: 0;
    border-left: 1px solid var(--border);
  }
  .file-tab {
    display: flex;
    align-items: center;
    flex: none;
    min-height: 38px;
    padding-right: 5px;
    border-right: 1px solid var(--border);
  }
  .file-tab.active {
    box-shadow: inset 0 2px var(--accent);
    background: var(--accent-soft);
  }
  .file-tab:not(.active):hover {
    color: var(--text);
    background: var(--field);
  }
  .select-tab {
    max-width: 220px;
    align-self: stretch;
    padding-inline: 11px 6px;
    border-radius: 0;
  }
  .file-tab.active .select-tab {
    color: var(--accent-fg);
  }
  .close-tab {
    padding: 2px;
    min-height: 21px;
    width: 21px;
    color: var(--text-muted);
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent-fg);
  }
  .expanded .file-heading {
    padding: 5px 10px 5px 14px;
    border-bottom: 1px solid var(--border);
  }
  .empty-editor {
    display: grid;
    justify-items: center;
    gap: 10px;
    margin: auto;
    padding: 16px;
    color: var(--text-muted);
    font-size: 14px;
  }
  .expanded > .hint,
  .expanded > .error {
    padding: 6px 12px;
    border-top: 1px solid var(--border);
  }

  @container editing (max-width: 560px) {
    .open span {
      display: none;
    }
  }
  @container editing (max-width: 340px) {
    .quick-open kbd {
      display: none;
    }
    .save span {
      display: none;
    }
    .save {
      padding-inline: 7px;
    }
  }
  @container workspace (max-width: 555px) {
    .columns.split {
      grid-template-columns: minmax(0, 1fr);
    }
    .split .branches {
      max-height: 144px;
    }
  }
  @container workspace (max-width: 460px) {
    .expanded .columns {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 29%) minmax(0, 1fr);
    }
    .expanded .hiddenTree {
      grid-template-rows: minmax(0, 0%) minmax(0, 1fr);
    }
    .expanded .editing-area {
      grid-column: 1;
      grid-row: 2;
    }
    .expanded .tree {
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
  }
</style>
