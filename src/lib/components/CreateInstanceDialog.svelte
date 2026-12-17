<script lang="ts">
  import {
    api,
    isCommandError,
    type Loader,
    type LoaderRelease,
    type VersionSummary,
  } from "#lib/api.ts";
  import { openModal } from "#lib/dialog.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import {
    hasHiddenBetas,
    LOADER_NAMES,
    LOADERS,
    preferredRelease,
    releaseOptions,
  } from "#lib/loaders.ts";
  import { createInstance } from "#lib/state/instances.svelte.ts";
  import Select from "./Select.svelte";

  let { open = $bindable() }: { open: boolean } = $props();

  let dialog: HTMLDialogElement;
  let versions = $state.raw<VersionSummary[] | null>(null);
  let name = $state("");
  let version = $state("");
  let showSnapshots = $state(false);
  let showOld = $state(false);
  let showBetas = $state(false);
  let loader = $state<Loader | null>(null);
  let loaderReleases = $state.raw<LoaderRelease[] | null>(null);
  let loaderVersion = $state("");
  let error = $state<string | null>(null);
  let loaderError = $state<string | null>(null);
  let submitting = $state(false);

  const visibleVersions = $derived(
    (versions ?? []).filter(
      (entry) =>
        entry.kind === "release" ||
        (showSnapshots && entry.kind === "snapshot") ||
        (showOld && (entry.kind === "old_beta" || entry.kind === "old_alpha")),
    ),
  );

  $effect(() => {
    const selected = loader;
    const gameVersion = version;
    loaderReleases = null;
    loaderVersion = "";
    loaderError = null;
    if (!selected || !gameVersion) {
      return;
    }

    let stale = false;
    api
      .loaderVersions(selected, gameVersion)
      .then((releases) => {
        if (stale) {
          return;
        }
        loaderReleases = releases;
        loaderVersion = preferredRelease(releases)?.version ?? "";
      })
      .catch((err) => {
        if (!stale) {
          loaderError = t(`errors.${isCommandError(err) ? err.kind : "core"}`);
        }
      });
    return () => {
      stale = true;
    };
  });

  $effect(() => {
    if (open) {
      openModal(dialog);
      void loadVersions();
    } else {
      dialog.close();
    }
  });

  async function loadVersions() {
    if (versions) {
      return;
    }
    try {
      versions = await api.versions();
      version ||= versions.find((entry) => entry.kind === "release")?.id ?? "";
    } catch (err) {
      error = t(`errors.${isCommandError(err) ? err.kind : "core"}`);
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    submitting = true;
    error = null;
    try {
      const pinned = loader && loaderVersion ? { loader, version: loaderVersion } : null;
      const fallbackName = loader ? `${LOADER_NAMES[loader]} ${version}` : version;
      await createInstance(name.trim() || fallbackName, version, pinned);
      name = "";
      open = false;
    } catch (err) {
      error = t(`errors.${isCommandError(err) ? err.kind : "core"}`);
    } finally {
      submitting = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-label={t("create.title")} onclose={() => (open = false)}>
  <form onsubmit={submit}>
    <h2>{t("create.title")}</h2>

    <label>
      <span>{t("create.name")}</span>
      <input bind:value={name} placeholder={t("create.namePlaceholder")} maxlength="64">
    </label>

    <div class="form-field">
      <label for="instance-version">{t("create.version")}</label>
      {#if versions}
        <Select
          id="instance-version"
          bind:value={version}
          options={visibleVersions.map((entry) => ({ value: entry.id, label: entry.id }))}
        />
      {:else}
        <div class="placeholder">{t("create.loadingVersions")}</div>
      {/if}
    </div>

    <div class="toggles">
      <label class="toggle">
        <input type="checkbox" bind:checked={showSnapshots}>
        <span>{t("create.snapshots")}</span>
      </label>
      <label class="toggle">
        <input type="checkbox" bind:checked={showOld}>
        <span>{t("create.oldVersions")}</span>
      </label>
    </div>

    <fieldset class="form-field">
      <legend>{t("create.loader")}</legend>
      <div class="segmented">
        {#each [null, ...LOADERS] as option (option)}
          <label>
            <input type="radio" name="loader" value={option} bind:group={loader}>
            <span>{option ? LOADER_NAMES[option] : t("create.vanilla")}</span>
          </label>
        {/each}
      </div>
    </fieldset>

    {#if loader}
      <div class="form-field">
        <label for="loader-version">{t("create.loaderVersion")}</label>
        {#if loaderError}
          <p class="error" role="alert">{loaderError}</p>
        {:else if !loaderReleases}
          <div class="placeholder">{t("create.loadingLoader")}</div>
        {:else if loaderReleases.length === 0}
          <p class="hint">{t("create.loaderUnsupported", { loader: LOADER_NAMES[loader] })}</p>
        {:else}
          <Select
            id="loader-version"
            bind:value={loaderVersion}
            options={releaseOptions(loaderReleases, showBetas, loaderVersion)}
          />
          {#if hasHiddenBetas(loaderReleases)}
            <label class="toggle">
              <input type="checkbox" bind:checked={showBetas}>
              <span>{t("create.loaderBetas")}</span>
            </label>
          {/if}
        {/if}
      </div>
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="actions">
      <button type="button" class="secondary" onclick={() => (open = false)}>
        {t("create.cancel")}
      </button>
      <button
        type="submit"
        class="primary"
        disabled={!version || (loader !== null && !loaderVersion) || submitting}
      >
        {t("create.submit")}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(486px, calc(100vw - 32px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    color: var(--text);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.24);
  }

  form {
    display: grid;
    gap: 14px;
    padding: 24px;
  }

  h2 {
    margin: 0 0 4px;
    font-family: var(--font-display);
    font-size: 22px;
    font-weight: var(--display-weight);
  }

  label:not(.toggle) {
    display: grid;
    gap: 6px;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
  }

  input:not([type="checkbox"]),
  .placeholder {
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }

  input::placeholder {
    color: var(--text-muted);
  }

  .placeholder {
    display: flex;
    align-items: center;
    color: var(--text-muted);
  }

  .segmented {
    display: grid;
    grid-auto-columns: 1fr;
    grid-auto-flow: column;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-sm);
    background: var(--field);
  }

  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: none;
  }

  legend {
    margin-bottom: 6px;
    padding: 0;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
  }

  .segmented label {
    display: grid;
    place-items: center;
    min-height: 34px;
    border-radius: 8px;
    cursor: pointer;
    color: var(--text);
    font-size: 13px;
    transition: background 150ms var(--ease);
  }

  .segmented label:hover {
    background: var(--field);
  }

  .segmented input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .segmented label:has(input:checked) {
    background: var(--segment);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.12);
    font-weight: 750;
  }

  .segmented label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }

  .toggles {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 20px;
  }

  .error {
    margin: 0;
    color: var(--danger);
    font-size: 13px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }

  .actions :global(button:hover:enabled) {
    filter: brightness(1.1);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .actions button {
    min-height: 36px;
    padding: 5px 18px;
    border: none;
    border-radius: var(--radius-sm);
    font-weight: 750;
  }

  .primary {
    background: var(--accent);
    color: var(--accent-text);
  }

  .primary:disabled {
    opacity: 0.5;
  }

  .secondary {
    background: var(--field);
  }
</style>
