<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { childPath, textFile } from "#lib/server-files.ts";
  import { serverFolder } from "#lib/state/server-folder.svelte.ts";
  import type { ServerWorkspace } from "#lib/state/server-workspace.svelte.ts";
  import ServerFileTree from "./ServerFileTree.svelte";

  let { workspace, folder }: { workspace: ServerWorkspace; folder: string } = $props();
  const listing = serverFolder(
    () => workspace,
    () => folder,
  );
  const expanded = new SvelteSet<string>();

  function toggle(path: string) {
    if (expanded.delete(path)) {
      workspace.folder = folder;
    } else {
      expanded.add(path);
      workspace.folder = path;
    }
  }
</script>

<ul
  aria-label={folder || t("workbench.title")}
  class={{ nested: !!folder }}
  aria-busy={listing.loading}
>
  {#each listing.items as item (item.name)}
    {@const path = childPath(folder, item.name)}
    <li>
      {#if item.directory}
        <button
          type="button"
          class="branch"
          aria-expanded={expanded.has(path)}
          onclick={() => toggle(path)}
        >
          <span aria-hidden="true">{expanded.has(path) ? "⌄" : "›"}</span>{item.name}
        </button>
        {#if expanded.has(path)}
          <ServerFileTree {workspace} folder={path} />
        {/if}
      {:else if textFile.test(item.name)}
        <button
          type="button"
          class="leaf"
          aria-current={workspace.session.selected === path ? "true" : undefined}
          onclick={() => workspace.openFile(path)}
          ondblclick={() => workspace.openEditor(path, true)}
        >
          {item.name}{workspace.drafts.has(path) ? " •" : ""}
        </button>
      {:else}
        <span class="binary">{item.name}</span>
      {/if}
    </li>
  {/each}
</ul>
{#if listing.error}
  <p role="alert">{listing.error}</p>
  <button type="button" onclick={listing.reload}>{t("account.retry")}</button>
{/if}

<style>
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .nested {
    margin-left: 10px;
    padding-left: 6px;
    border-left: 1px solid var(--border);
  }
  button,
  .binary {
    display: block;
    width: 100%;
    min-height: 28px;
    padding: 3px 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text);
    text-align: left;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  button:hover {
    background: var(--field);
  }
  [aria-current] {
    background: var(--accent-soft);
    color: var(--accent-fg);
  }
  .branch span {
    display: inline-block;
    width: 16px;
  }
  .leaf,
  .binary {
    padding-left: 24px;
  }
  .binary {
    color: var(--text-muted);
  }
  p {
    color: var(--danger);
    font-size: 12px;
  }
</style>
