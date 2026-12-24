<script lang="ts">
  import { onMount } from "svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import ServerCodeEditor from "#lib/components/ServerCodeEditor.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { FileEditor } from "#lib/state/file-editor.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";

  const editor = new FileEditor();
  const file = $derived(editor.file);
  const title = $derived(file?.name ?? t("workbench.editorTitle"));

  onMount(editor.mount);
</script>

<svelte:head>
  <title>{editor.dirty ? "● " : ""}{title} · Selene</title>
</svelte:head>

<section aria-busy={editor.busy}>
  <header>
    <h1 {@attach overflowTooltip(title)}>{title}</h1>
    {#if file}
      {#if editor.dirty}
        <span class="dirty">{t("workbench.dirty")}</span>
      {:else if file.readOnly}
        <span>{t("workbench.readOnly")}</span>
      {/if}
      <button
        type="button"
        class="icon-button"
        aria-label={t("servers.reload")}
        title={t("servers.reload")}
        disabled={editor.busy}
        onclick={editor.reload}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M20 5v6h-6M20 11a8 8 0 1 0-2 6" />
        </svg>
      </button>
      {#if !file.readOnly}
        <button
          type="button"
          class="pill-button primary"
          aria-keyshortcuts="Control+S"
          title={`${t("servers.save")} (Ctrl+S)`}
          disabled={editor.busy || !editor.dirty}
          onclick={editor.save}
        >
          {t("servers.save")}
        </button>
      {/if}
    {/if}
  </header>
  {#if editor.error}
    <div role="alert" class={{ empty: !file }}>
      {editor.error}
      {#if !file}
        <button type="button" class="pill-button" disabled={editor.busy} onclick={editor.reload}>
          {t("account.retry")}
        </button>
      {/if}
    </div>
  {/if}
  {#if file}
    <ServerCodeEditor
      expanded
      path={file.name}
      value={editor.text}
      eol={editor.saved.eol}
      readonly={file.readOnly || editor.loading}
      label={file.name}
      onedit={(value) => (editor.text = value)}
      onsave={editor.save}
    />
  {/if}
</section>

<ConfirmDialog
  bind:open={
    () => !!editor.confirm,
    (open) => {
      if (!open) editor.confirm = null;
    }
  }
  title={t("workbench.dirty")}
  message={t("workbench.discardAsk", { path: title })}
  confirmLabel={t("workbench.discard")}
  onconfirm={editor.discard}
/>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    height: 100dvh;
    padding: 8px 12px 12px;
    color: var(--text);
    background: var(--background);
  }

  header,
  [role="alert"] {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 38px;
    font-size: 13px;
  }

  section :global(.code-editor) {
    overflow: hidden;
    border-radius: var(--radius-md);
  }

  h1 {
    min-width: 0;
    overflow: hidden;
    margin: 0 auto 0 4px;
    font: inherit;
    font-size: 15px;
    font-weight: 650;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  span {
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .dirty::before {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 7px;
    background: var(--accent);
    border-radius: 50%;
    content: "";
  }

  svg {
    display: block;
    width: 17px;
    height: 17px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.8;
  }

  [role="alert"] {
    justify-content: space-between;
    padding-inline: 4px;
    color: var(--danger-text);
  }

  .empty {
    flex: 1;
    flex-direction: column;
    justify-content: center;
    gap: 20px;
    color: var(--text);
    text-align: center;
  }

  button {
    flex-shrink: 0;
  }
</style>
