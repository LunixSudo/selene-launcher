<script lang="ts">
  import { api, type Instance } from "#lib/api.ts";
  import { COVERS, coverOf, DEFAULT_ICON, ICON_KEYS, ICONS, iconOf } from "#lib/appearance.ts";
  import { availableName } from "#lib/available-name.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { shortcutIcon } from "#lib/shortcut-icon.ts";
  import { library, patchInstance } from "#lib/state/instances.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import Dialog from "./Dialog.svelte";
  import DisplayName from "./DisplayName.svelte";
  import NameField from "./NameField.svelte";

  let { instance, open = $bindable() }: { instance: Instance; open: boolean } = $props();

  let name = $state("");
  let icon = $state<string | null>(null);
  let cover = $state<string | null>(null);
  let group = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);
  const resolved = $derived(
    open && name.trim() !== instance.name
      ? availableName(name, library.instances, instance.id)
      : instance.name,
  );

  $effect(() => {
    if (open) {
      name = instance.name;
      icon = instance.icon ?? DEFAULT_ICON;
      cover = instance.cover;
      group = instance.group ?? "";
      error = null;
    }
  });

  const groups = $derived(
    [
      ...new Set(library.instances.map((entry) => entry.group).filter((name) => name !== null)),
    ].sort(),
  );

  async function save() {
    saving = true;
    error = null;
    try {
      const updated = await api.updateInstance(instance, resolved, icon, cover, group || null);
      open = false;
      if (
        !patchInstance(updated, {
          name: updated.name,
          icon: updated.icon,
          cover: updated.cover,
          group: updated.group,
        })
      )
        return;
      void shortcutIcon(updated)
        .then((png) => api.updateShortcut(updated, png))
        .catch(() => {});
    } catch (err) {
      error = describeError(err);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title={t("edit.title")} width={508} onsubmit={save} busy={saving}>
  <div class="preview" style:background={coverOf(instance.id, cover)}>
    <span class="tile">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d={iconOf(icon)} /></svg>
    </span>
    <span class="name"><DisplayName name={resolved || instance.name} /></span>
  </div>

  <div class="fields">
    <NameField label={t("edit.name")} requested={name} {resolved} bind:value={name} required />
    <label class="form-field">
      <span>{t("edit.group")}</span>
      <input
        bind:value={group}
        maxlength="32"
        list="instance-groups"
        placeholder={t("edit.groupPlaceholder")}
      >
      <datalist id="instance-groups">
        {#each groups as name (name)}
          <option value={name}></option>
        {/each}
      </datalist>
    </label>
  </div>

  <fieldset>
    <legend>{t("edit.icon")}</legend>
    <div class="icons">
      {#each ICON_KEYS as key (key)}
        {const label = $derived(t(`edit.icons.${key}`))}
        <label class="choice" {@attach tooltip(label)}>
          <input type="radio" name="icon" value={key} bind:group={icon} aria-label={label}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d={ICONS[key]} /></svg>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset>
    <legend>{t("edit.cover")}</legend>
    <div class="covers">
      {#each Object.entries(COVERS) as [key, gradient] (key)}
        <label class="choice swatch" style:background={gradient}>
          <input type="radio" name="cover" value={key} bind:group={cover} aria-label={key}>
        </label>
      {/each}
    </div>
  </fieldset>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => (open = false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={saving}>{t("edit.save")}</button>
  {/snippet}
</Dialog>

<style>
  svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .preview {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    height: clamp(68px, 100vh - 536px, 104px);
    padding: 14px;
    border-radius: var(--radius-md);
    image-rendering: pixelated;
  }

  .tile {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 1px solid rgb(255 255 255 / 0.35);
    border-radius: 14px;
    background: rgb(255 255 255 / 0.2);
    backdrop-filter: var(--overlay-blur, blur(10px));
  }

  .tile svg {
    width: 26px;
    height: 26px;
    stroke: #ffffff;
  }

  .name {
    overflow: hidden;
    color: #ffffff;
    font-size: 16px;
    font-weight: 800;
    text-overflow: ellipsis;
    text-shadow:
      0 1px 2px rgb(0 0 0 / 0.45),
      0 2px 12px rgb(0 0 0 / 0.4);
    white-space: nowrap;
  }

  .fields {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: 12px;
  }

  .fields input {
    min-width: 0;
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: none;
  }

  legend {
    margin-bottom: 8px;
    padding: 0;
    color: var(--text-muted);
    font-size: 12px;
  }

  .icons,
  .covers {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 6px;
  }

  .icons {
    grid-template-columns: repeat(6, 1fr);
  }

  .icons svg {
    width: 23px;
    height: 23px;
  }

  .choice {
    display: grid;
    place-items: center;
    height: 40px;
    border: 2px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--field);
    cursor: pointer;
    transition:
      border-color 150ms var(--ease),
      background-color 150ms var(--ease),
      color 150ms var(--ease);
  }

  .swatch {
    height: 32px;
  }

  .choice:hover {
    border-color: var(--border);
  }

  .choice:has(input:checked) {
    border-color: var(--accent);
  }

  .choice:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .icons .choice:hover {
    background: color-mix(in srgb, var(--text) 8%, var(--field));
  }

  .icons .choice:has(input:checked) {
    color: var(--accent-fg);
    background: color-mix(in srgb, var(--accent) 15%, var(--field));
  }

  .choice input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .error {
    margin: 0;
    color: var(--danger);
    font-size: 13px;
  }

  @media (max-height: 632px) {
    .preview {
      padding: 10px 12px;
    }

    .choice {
      height: 34px;
    }

    .swatch {
      height: 26px;
    }
  }

  @media (max-width: 480px) {
    .fields {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
