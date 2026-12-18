<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText } from "#lib/i18n/local-servers.ts";
  import { childPath } from "#lib/server-files.ts";
  import { serverFolder } from "#lib/state/server-folder.svelte.ts";
  import type { ServerWorkspace } from "#lib/state/server-workspace.svelte.ts";
  import EditorIcon, { fileIcon } from "./EditorIcon.svelte";
  import ServerFileTree from "./ServerFileTree.svelte";

  let {
    workspace,
    folder,
    flat = false,
  }: {
    workspace: ServerWorkspace;
    folder: string;
    flat?: boolean;
  } = $props();
  const listing = serverFolder(
    () => workspace,
    () => folder,
  );
</script>

<ul
  aria-label={folder || t("workbench.title")}
  class={{ nested: !!folder && !flat, flat }}
  aria-busy={listing.loading}
>
  {#each listing.items as item (item.name)}
    {@const path = childPath(folder, item.name)}
    <li>
      {#if item.directory}
        {@const open = workspace.openedFolders.has(path)}
        <button
          type="button"
          class="branch"
          title={path}
          aria-expanded={flat ? undefined : open}
          disabled={workspace.busy}
          onclick={() => {
            if (flat) workspace.folder = path;
            else workspace.toggleFolder(path);
          }}
        >
          {#if !flat}
            <span class="arrow"><EditorIcon name="chevron" size={12} /></span>
          {/if}
          <span class="folder"><EditorIcon name="folder" /></span>
          <span class="name">{item.name}</span>
          {#if flat}
            <EditorIcon name="chevron" size={12} />
          {/if}
        </button>
        {#if open && !flat}
          <ServerFileTree {workspace} folder={path} />
        {/if}
      {:else if item.editable}
        {@const glyph = fileIcon(item.name)}
        <button
          type="button"
          class="leaf"
          disabled={workspace.busy}
          title={path}
          aria-current={workspace.session.selected === path ? "true" : undefined}
          onclick={() => workspace.openFile(path)}
          ondblclick={() => workspace.openEditor(path, true)}
        >
          <span class={glyph}><EditorIcon name={glyph} /></span>
          <span class="name">{item.name}</span>
          {#if workspace.drafts.has(path)}
            <span class="modified"><span class="sr-only">{t("workbench.dirty")}</span></span>
          {/if}
        </button>
      {:else}
        <span class="binary" title={path}>
          <EditorIcon name={/\.(jar|zip|gz|rar|7z)$/i.test(item.name) ? "archive" : "file"} />
          <span class="name">{item.name}</span>
        </span>
      {/if}
    </li>
  {/each}
  {#if listing.error}
    <li class="message">
      <p role="alert">{listing.error}</p>
      <button type="button" onclick={listing.reload}>{t("account.retry")}</button>
    </li>
  {:else if !listing.items.length}
    <li class="message">{listing.loading ? serverText("loading") : t("workbench.empty")}</li>
  {/if}
</ul>

<style>
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    min-width: 0;
  }
  .nested {
    margin-left: 11px;
    padding-left: 5px;
    border-left: 1px solid var(--border);
  }
  li {
    min-width: 0;
  }
  button,
  .binary {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    min-height: 28px;
    padding: 4px 8px 4px 5px;
    border: 0;
    border-radius: 6px;
    outline-offset: -2px;
    background: transparent;
    color: var(--text-2);
    text-align: left;
    font-size: 13px;
  }
  button:hover:enabled {
    background: var(--field);
    color: var(--text);
  }
  button[aria-current],
  button[aria-current]:hover:enabled {
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-weight: 750;
  }
  .name {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .branch {
    color: var(--text);
  }
  .arrow,
  .folder,
  .code,
  .file,
  .config {
    display: flex;
  }
  .arrow {
    color: var(--text-muted);
    margin-right: -4px;
  }
  [aria-expanded="true"] .arrow {
    transform: rotate(90deg);
  }
  .folder {
    color: light-dark(#9d6509, #eac282);
  }
  .code {
    color: light-dark(#146583, #89cde8);
  }
  .config {
    color: var(--accent-fg);
  }
  .modified {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent-fg);
  }
  .leaf,
  .binary {
    padding-left: 20px;
  }
  .binary,
  .message {
    color: var(--text-muted);
  }
  .flat .leaf,
  .flat .binary {
    padding-left: 5px;
  }
  .message {
    padding: 6px;
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    color: var(--danger-text);
  }
</style>
