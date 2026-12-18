<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { openModal } from "#lib/dialog.ts";
  import { externalLinks } from "#lib/external-links.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { renderMarkup } from "#lib/markup.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import type { Privacy } from "#lib/state/privacy.svelte.ts";
  import privacyEn from "../../../PRIVACY.md?raw";
  import privacyRu from "../../../PRIVACY.ru.md?raw";

  let { privacy }: { privacy: Privacy } = $props();

  const titleId = $props.id();
  const readFailed = $derived(privacy.phase === "readFailed");
  const saving = $derived(privacy.phase === "saving");
  const policy = $derived(renderMarkup(locale() === "ru" ? privacyRu : privacyEn, "markdown"));
  let dialog: HTMLDialogElement;
  let retry = $state<HTMLButtonElement>();

  onMount(() => {
    const modal = dialog;
    openModal(modal);
    retry?.focus();
    return () => modal.close();
  });
</script>

<dialog bind:this={dialog} aria-labelledby={titleId} oncancel={(event) => event.preventDefault()}>
  <h2 id={titleId}>{t("privacy.title")}</h2>
  {#if readFailed}
    <p role="alert">{t("privacy.readFailed")}</p>
  {:else}
    <p class="lead">
      {privacy.updated ? t("privacy.updated") : t("privacy.lead")}
      {#if privacy.phase === "saveFailed"}
        <span role="alert">{t("privacy.saveFailed")}</span>
      {/if}
    </p>
    <div class="policy" {@attach externalLinks} {@attach scrollFade}>{@html policy}</div>
  {/if}
  <div class="actions">
    <button type="button" disabled={saving} onclick={() => getCurrentWindow().close()}>
      {readFailed ? t("window.close") : t("privacy.decline")}
    </button>
    {#if readFailed}
      <button bind:this={retry} type="button" class="primary" onclick={() => privacy.check()}>
        {t("account.retry")}
      </button>
    {:else}
      <button type="button" class="primary" disabled={saving} onclick={() => privacy.accept()}>
        {t("privacy.accept")}
      </button>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    display: none;
    width: min(640px, calc(100vw - 32px));
    max-height: calc(100vh - 64px);
    padding: 24px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    color: var(--text);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.24);
  }

  dialog[open] {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr) auto;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: var(--display-weight);
  }

  .lead {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }

  [role="alert"] {
    display: block;
    margin: 4px 0 0;
    color: var(--danger-text);
    font-size: 14px;
  }

  .policy {
    min-height: 0;
    overflow-y: auto;
    padding: 4px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--field);
    font-size: 13px;
    line-height: 1.5;
  }

  .policy :global(h1) {
    display: none;
  }

  .policy :global(h2) {
    margin: 16px 0 6px;
    font-size: 14px;
  }

  .policy :global(table) {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .policy :global(th),
  .policy :global(td) {
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  .actions {
    display: flex;
    grid-row: 4;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  .actions button {
    height: 36px;
    padding: 0 16px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--field);
    color: var(--text);
    font-weight: 600;
  }

  .actions .primary {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-text);
  }
</style>
