<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import ServerWorkspace from "#lib/components/ServerWorkspace.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { editorPage } from "#lib/state/server-editor-page.svelte.ts";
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

<section class="studio" class:detached>
  <header>
    {#if !detached}
      <a href={`/servers?server=${encodeURIComponent(id)}`} aria-label={t("window.back")}
        >‹ {t("window.back")}</a
      >
    {/if}
    <h1>{server?.name ?? t("workbench.editorTitle")}</h1>
    {#if server}
      <span>{t("workbench.editorTitle")}</span>
    {/if}
  </header>
  {#if editor.error}
    <p role="alert">{editor.error}</p>
    <button type="button" class="pill-button" onclick={editor.reload}>{t("account.retry")}</button>
  {:else if server}
    {#key id}
      <ServerWorkspace {id} {initialPath} {detached} expanded running={editor.running} />
    {/key}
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
    padding: 8px;
    color: var(--text);
    background: var(--background);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
    padding: 4px 2px;
  }
  h1 {
    margin: 0;
    font-size: clamp(18px, 2.4vw, 27px);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  header span,
  header a {
    color: var(--text-muted);
    font-size: 13px;
  }
  a:hover {
    color: var(--text);
  }
  p[role="alert"] {
    color: var(--danger);
  }
</style>
