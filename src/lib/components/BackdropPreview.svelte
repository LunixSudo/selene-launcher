<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { backdropPreview as preview } from "#lib/state/backdrop-preview.svelte.ts";

  function onkeydown(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      if (!event.repeat) preview.step(event.key === "ArrowLeft" ? -1 : 1);
    }
  }
</script>

<svelte:window {onkeydown} />

<dialog
  aria-label={t("settings.previewBackdrop")}
  {@attach (node) => node.showModal()}
  onclose={(event) => preview.close(event.currentTarget.returnValue === "apply")}
>
  <form method="dialog">
    <button
      class="icon-button"
      type="button"
      aria-label={t("settings.previousBackdrop")}
      onclick={() => preview.step(-1)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
    <strong aria-live="polite" aria-atomic="true">
      {#if preview.kind}
        {t(`backdrops.${preview.kind}`)}
      {/if}
    </strong>
    <button
      class="icon-button"
      type="button"
      aria-label={t("settings.nextBackdrop")}
      onclick={() => preview.step(1)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg>
    </button>
    <button class="pill-button primary" type="submit" value="apply">
      {t("settings.useBackdrop")}
    </button>
    <button class="icon-button" type="submit" value="cancel" aria-label={t("window.close")}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M6 18L18 6" /></svg>
    </button>
  </form>
</dialog>

<style>
  dialog {
    position: fixed;
    inset: auto 0 32px;
    margin: 0 auto;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
    color: var(--text);
    box-shadow: 0 10px 32px rgb(9 7 28 / 0.18);
    backdrop-filter: var(--glass);
  }

  dialog::backdrop {
    background: transparent;
    backdrop-filter: none;
  }

  form {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  strong {
    width: 10em;
    text-align: center;
    font-size: 15px;
  }

  .primary {
    margin: 0 4px 0 8px;
  }

  @starting-style {
    dialog[open] {
      opacity: 0;
      translate: 0 12px;
    }
  }

  dialog[open] {
    transition:
      opacity 200ms var(--ease),
      translate 330ms var(--spring);
  }
</style>
