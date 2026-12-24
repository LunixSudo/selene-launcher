<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import EditorIcon from "#lib/components/EditorIcon.svelte";
  import ServerWorkspace from "#lib/components/ServerWorkspace.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText } from "#lib/i18n/local-servers.ts";
  import { engines } from "#lib/local-servers.ts";
  import { editorPage } from "#lib/state/server-editor-page.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import { page } from "$app/state";

  const id = $derived(page.url.searchParams.get("server") ?? "");
  const initialPath = $derived(page.url.searchParams.get("file") ?? "");
  const detached = getCurrentWindow().label.startsWith("editor-server-");
  const editor = editorPage(() => id);
  const server = $derived(editor.server);
</script>

<svelte:head>
  <title>{server ? `${server.name} · ` : ""}{t("workbench.editorTitle")} · Selene</title>
</svelte:head>

<section class={["studio", "reveal", { detached }]}>
  <header>
    {#if !detached}
      <a
        href={`/servers?server=${encodeURIComponent(id)}`}
        title={t("window.back")}
        aria-label={t("window.back")}
      >
        <EditorIcon name="back" size={18} />
      </a>
    {:else}
      <EditorIcon name="editor" size={18} />
    {/if}
    <h1 {@attach overflowTooltip(server?.name ?? t("workbench.editorTitle"))}>
      {server?.name ?? t("workbench.editorTitle")}
    </h1>
    {#if server}
      <span>{engines[server.engine]} {server.version}</span>
      <span class="title">{t("workbench.editorTitle")}</span>
    {/if}
  </header>
  {#if editor.error}
    <div class="feedback reveal">
      <p role="alert">{editor.error}</p>
      <button type="button" class="pill-button" onclick={editor.reload}>
        {t("account.retry")}
      </button>
    </div>
  {:else if server}
    {#key id}
      <ServerWorkspace
        {id}
        version={server.version}
        {initialPath}
        {detached}
        expanded
        running={editor.running}
      />
    {/key}
  {:else}
    <p role="status" class="feedback reveal">{serverText("loading")}</p>
  {/if}
</section>

<style>
  .studio {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    height: 100%;
    min-height: 0;
  }
  .detached {
    height: 100dvh;
    padding: 6px 10px 10px;
    color: var(--text);
    background: var(--background);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 32px;
    padding: 0 4px;
  }
  h1 {
    margin: 0;
    font: var(--display-weight) 18px / 1.25 var(--font-display);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  header span {
    flex: none;
    color: var(--text-muted);
    font-size: 13px;
  }
  .title {
    margin-left: auto;
  }
  a {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: var(--radius-sm);
    color: var(--text-2);
  }
  a:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  .feedback {
    text-align: center;
    margin: auto;
    color: var(--text-muted);
  }
  p[role="alert"] {
    color: var(--danger-text);
    overflow-wrap: anywhere;
  }
</style>
