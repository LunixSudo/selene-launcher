<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import {
    ACCENTS,
    BEAUTIFUL,
    currentLook,
    FAST,
    type Look,
    matchesLook,
    settings,
  } from "#lib/state/settings.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  const NAME_LENGTH = 24;

  let naming = $state(false);
  let name = $state("");
  let input = $state<HTMLInputElement>();

  $effect(() => {
    if (naming) {
      input?.focus();
    }
  });

  function apply(look: Partial<Look>) {
    Object.assign(settings, look);
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      return;
    }
    settings.presets = [
      ...settings.presets.filter((preset) => preset.name !== trimmed),
      { name: trimmed, look: currentLook() },
    ];
    naming = false;
    name = "";
  }

  function cancelOnEscape(event: KeyboardEvent) {
    if (event.key === "Escape") {
      naming = false;
    }
  }

  function remove(index: number) {
    settings.presets = settings.presets.filter((_, at) => at !== index);
  }
</script>

<div class="presets">
  <button type="button" class="preset" aria-pressed={matchesLook(FAST)} onclick={() => apply(FAST)}>
    <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M11 2L3.5 11H9l-1 7 8.5-10H11z" /></svg>
    {t("welcome.fast")}
  </button>
  <button
    type="button"
    class="preset"
    aria-pressed={matchesLook(BEAUTIFUL)}
    onclick={() => apply(BEAUTIFUL)}
  >
    <svg viewBox="0 0 20 20" aria-hidden="true">
      <path
        d="M8 5c.8 4 2 5.2 6 6-4 .8-5.2 2-6 6-.8-4-2-5.2-6-6 4-.8 5.2-2 6-6ZM15 2v5m-2.5-2.5h5"
      />
    </svg>
    {t("welcome.beautiful")}
  </button>
  {#each settings.presets as preset, index (preset.name)}
    <span class="preset own">
      <button
        type="button"
        class="apply"
        aria-pressed={matchesLook(preset.look)}
        onclick={() => apply(preset.look)}
      >
        <span class="color" style:background={ACCENTS[preset.look.accent]}></span>
        <span class="name">{preset.name}</span>
      </button>
      <button
        type="button"
        class="remove"
        aria-label={t("settings.deletePreset", { name: preset.name })}
        {@attach tooltip(t("settings.deletePreset", { name: preset.name }))}
        onclick={() => remove(index)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7" /></svg>
      </button>
    </span>
  {/each}
  {#if naming}
    <form class="naming" onsubmit={save}>
      <input
        bind:this={input}
        bind:value={name}
        maxlength={NAME_LENGTH}
        placeholder={t("settings.presetName")}
        aria-label={t("settings.presetName")}
        spellcheck="false"
        onkeydown={cancelOnEscape}
      >
      <button type="submit" class="preset active" disabled={!name.trim()}>
        {t("settings.savePresetConfirm")}
      </button>
    </form>
  {:else}
    <button type="button" class="preset add" onclick={() => (naming = true)}>
      <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12M10 4v12" /></svg>
      {t("settings.savePreset")}
    </button>
  {/if}
</div>

<style>
  .presets {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  @container (max-width: 825px) {
    .presets {
      justify-content: flex-start;
    }
  }

  .preset {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    max-width: 100%;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--field);
    font-size: 13px;
    font-weight: 750;
    transition:
      background 150ms var(--ease),
      border-color 150ms var(--ease);
  }

  .own {
    gap: 2px;
    padding: 0 4px 0 14px;
  }

  button.preset:hover:enabled,
  .own:hover {
    border-color: var(--accent);
  }

  .preset.active,
  .preset[aria-pressed="true"],
  .own:has([aria-pressed="true"]) {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-text);
  }

  .add {
    border-style: dashed;
    background: transparent;
    color: var(--text-2);
  }

  .apply {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .color {
    width: 12px;
    height: 12px;
    flex: none;
    border: 1px solid var(--edge-top);
    border-radius: 50%;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .own button {
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    color: inherit;
  }

  .remove {
    display: grid;
    flex: none;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    opacity: 0.6;
  }

  .remove:hover {
    background: rgb(0 0 0 / 0.15);
    opacity: 1;
  }

  svg {
    width: 16px;
    height: 16px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .remove svg {
    width: 13px;
    height: 13px;
  }

  .naming {
    display: flex;
    gap: 6px;
  }

  .naming input {
    width: 170px;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
</style>
