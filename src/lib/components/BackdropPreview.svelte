<script lang="ts">
  import { MAX_SPEED, MIN_SPEED, NAME_LENGTH } from "#lib/backdrops/designs.ts";
  import { designLabels } from "#lib/backdrops/labels.ts";
  import { isShader } from "#lib/backdrops.ts";
  import { openModal } from "#lib/dialog.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import {
    backdropDesign,
    backdropPreview as preview,
  } from "#lib/state/backdrop-preview.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  const labels = $derived(designLabels());
  const title = $derived(
    preview.draft ? (preview.editing ? labels.edit : labels.create) : t("settings.previewBackdrop"),
  );
  const saved = $derived(backdropDesign(preview.selected));
  const caption = $derived(preview.draft?.shader ?? preview.selected);

  function show(dialog: HTMLDialogElement) {
    if (!preview.active || dialog.open) return;
    // Escape preserves the previous submit value when a native dialog is reused.
    dialog.returnValue = "";
    openModal(dialog);
  }

  function onkeydown(event: KeyboardEvent) {
    if (
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.target instanceof HTMLInputElement
    ) {
      return;
    }
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      if (!event.repeat) preview.step(event.key === "ArrowLeft" ? -1 : 1);
    }
  }

  function close(result: string) {
    if (result === "remove") preview.remove();
    else preview.close(result === "apply");
  }
</script>

<dialog
  aria-label={title}
  {@attach show}
  {onkeydown}
  oncancel={(event) => {
    if (preview.confirming) {
      event.preventDefault();
      preview.confirming = false;
    }
  }}
  onclose={(event) => close(event.currentTarget.returnValue)}
>
  <form method="dialog">
    {#if preview.confirming}
      <div class="confirm" role="alert">
        <strong>{t("delete.title", { name: saved?.name ?? "" })}</strong>
        <p>{labels.restore}</p>
        <div class="actions">
          <button type="button" class="pill-button" onclick={() => (preview.confirming = false)}>
            {t("account.cancel")}
          </button>
          <button type="submit" class="pill-button remove" value="remove">
            {t("delete.confirm")}
          </button>
        </div>
      </div>
    {:else}
      {#if preview.draft}
        <div class="editor">
          <label class="form-field">
            {t("edit.name")}
            <input
              type="text"
              bind:value={preview.draft.name}
              required
              maxlength={NAME_LENGTH}
              spellcheck="false"
              autocomplete="off"
            >
          </label>
          <label class="slider">
            <span>{labels.hue}</span>
            <span aria-hidden="true">{preview.draft.hue}°</span>
            <input
              type="range"
              class="range hue"
              style:--angle={preview.draft.hue}
              bind:value={preview.draft.hue}
              min="-180"
              max="180"
              aria-valuetext={`${preview.draft.hue}°`}
            >
          </label>
          <label class="slider">
            <span>{labels.speed}</span>
            <span aria-hidden="true">{preview.draft.speed}%</span>
            <input
              type="range"
              class="range"
              style:--fraction={(preview.draft.speed - MIN_SPEED) / (MAX_SPEED - MIN_SPEED)}
              bind:value={preview.draft.speed}
              min={MIN_SPEED}
              max={MAX_SPEED}
              step="5"
              aria-valuetext={`${preview.draft.speed}%`}
            >
          </label>
          <label class="toggle">
            <input class="switch" type="checkbox" bind:checked={preview.draft.mirror}>
            {labels.mirror}
          </label>
          {#if !motionEnabled()}
            <span class="paused">{labels.paused}</span>
          {/if}
        </div>
      {/if}
      <div class="actions">
        <button
          class="icon-button"
          type="button"
          aria-label={t("settings.previousBackdrop")}
          onclick={() => preview.step(-1)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
        </button>
        <strong class="name" aria-live="polite" aria-atomic="true">
          {isShader(caption) ? t(`backdrops.${caption}`) : saved?.name}
        </strong>
        <button
          class="icon-button"
          type="button"
          aria-label={t("settings.nextBackdrop")}
          onclick={() => preview.step(1)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg>
        </button>
        {#if preview.editing}
          <button
            class="icon-button danger"
            type="button"
            aria-label={t("delete.title", { name: saved?.name ?? "" })}
            {@attach tooltip(t("delete.confirm"))}
            onclick={() => (preview.confirming = true)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3 6h18M9 6V3h6v3m-10 0 1 15h12l1-15M10 10v7m4-7v7" />
            </svg>
          </button>
        {/if}
        <button
          class="pill-button primary"
          type="submit"
          disabled={!!preview.draft && !preview.draft.name.trim()}
          value="apply"
        >
          {preview.draft ? t("edit.save") : t("settings.useBackdrop")}
        </button>
        <button
          class="icon-button"
          type="submit"
          value="cancel"
          formnovalidate
          aria-label={t("window.close")}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M6 18L18 6" /></svg>
        </button>
      </div>
    {/if}
  </form>
</dialog>

<style>
  dialog {
    position: fixed;
    inset: auto 0 32px;
    margin: 0 auto;
    padding: 8px;
    max-width: calc(100vw - 32px);
    max-height: calc(100dvh - 52px);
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

  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .name {
    width: 10em;
    min-width: 0;
    overflow-wrap: anywhere;
    text-align: center;
    font-size: 15px;
  }

  .primary {
    margin: 0 4px 0 auto;
  }

  .editor {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: 12px 20px;
    width: min(568px, 100%);
    padding: 6px 10px 12px;
    margin-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }

  .editor input {
    min-width: 0;
  }

  .toggle {
    grid-column: span 2;
  }

  .slider {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .slider input {
    grid-column: 1 / -1;
    width: 100%;
    height: 36px;
  }

  .hue {
    --thumb: hsl(calc(247 + var(--angle)) 76% 57%);
    --track: linear-gradient(
      to right,
      #cdec65,
      #4adb9d,
      #5dbffc,
      #8073ff,
      #ef69ca,
      #ff9970,
      #cdec65
    );
  }

  .paused {
    align-self: center;
    text-align: right;
    color: var(--text-2);
    font-size: 12px;
  }

  .confirm {
    width: min(380px, calc(100vw - 56px));
    padding: 8px;
    overflow-wrap: anywhere;
  }

  .confirm p {
    color: var(--text-2);
    margin: 6px 0 14px;
  }

  .confirm .actions {
    justify-content: flex-end;
  }

  .remove {
    color: var(--danger-text);
  }

  @media (width <= 660px) {
    .editor {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .form-field {
      grid-column: span 2;
    }

    .paused {
      grid-column: span 2;
      text-align: left;
    }
  }
</style>
