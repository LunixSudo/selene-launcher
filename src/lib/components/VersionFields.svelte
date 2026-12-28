<script lang="ts">
  import type { Loader } from "#lib/api.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { hasHiddenBetas, LOADER_NAMES, releaseOptions } from "#lib/loaders.ts";
  import type { VersionChoices } from "#lib/state/version-choices.svelte.ts";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  let { choices }: { choices: VersionChoices } = $props();
  const id = $props.id();
  let showBetas = $state(false);
  const loaders = $derived([
    { value: "vanilla" as const, label: t("create.vanilla") },
    ...choices.loaders.map((value) => ({ value, label: LOADER_NAMES[value] })),
  ]);

  function chooseLoader(value: Loader | "vanilla") {
    void choices.chooseLoader(value === "vanilla" ? null : value);
  }
</script>

{#snippet retry(message: string, action: () => void)}
  <div class="failure">
    <p role="alert">{message}</p>
    <button type="button" class="pill-button" onclick={action}>{t("account.retry")}</button>
  </div>
{/snippet}

<div class="form-field">
  <label for="{id}-game">{t("create.version")}</label>
  {#if choices.error}
    {@render retry(choices.error, () => choices.load())}
  {:else if choices.games}
    <Select
      id="{id}-game"
      bind:value={() => choices.game, (value) => choices.chooseGame(value)}
      options={choices.options}
    />
  {:else}
    <div class="placeholder" role="status">{t("create.loadingVersions")}</div>
  {/if}
</div>

{#if !choices.current}
  <div class="toggles">
    <label class="toggle reveal">
      <input
        type="checkbox"
        checked={choices.snapshots}
        onchange={(e) => choices.filter("snapshots", e.currentTarget.checked)}
      >
      <span>{t("create.snapshots")}</span>
    </label>
    <label class="toggle reveal">
      <input
        type="checkbox"
        checked={choices.old}
        onchange={(e) => choices.filter("old", e.currentTarget.checked)}
      >
      <span>{t("create.oldVersions")}</span>
    </label>
  </div>

  {#if choices.hasLegacyLoaders}
    <div class="form-field">
      <label for="{id}-loader">{t("create.loader")}</label>
      <Select
        id="{id}-loader"
        options={loaders}
        placeholder="—"
        bind:value={() => choices.loader ?? "vanilla", chooseLoader}
      />
    </div>
  {:else}
    <div class="form-field loaders">
      <span>{t("create.loader")}</span>
      <Segmented
        name="{id}-loader"
        label={t("create.loader")}
        options={loaders}
        bind:value={() => choices.loader ?? "vanilla", chooseLoader}
      />
    </div>
  {/if}
{/if}

{#if choices.loader && choices.game}
  {const loader = $derived(LOADER_NAMES[choices.loader])}
  <div class="form-field">
    <label for="{id}-build"
      >{choices.current
        ? t("changeVersion.loaderVersion", { loader })
        : t("create.loaderVersion")}</label
    >
    {#if choices.loaderError}
      {@render retry(choices.loaderError, () => choices.loadBuilds())}
    {:else if !choices.builds}
      <div class="placeholder" role="status">{t("create.loadingLoader")}</div>
    {:else if choices.builds.length === 0}
      {#if choices.current?.loader && choices.current.version === choices.game}
        <output id="{id}-build" class="placeholder">{choices.current.loader.version}</output>
      {:else}
        <p class="hint reveal" role="status">
          {choices.current
            ? t("errors.unsupportedLoader")
            : t("create.loaderUnsupported", { loader })}
        </p>
      {/if}
    {:else}
      <Select
        id="{id}-build"
        placeholder={choices.current?.loader?.version}
        bind:value={() => choices.build, (value) => choices.chooseBuild(value)}
        options={releaseOptions(choices.builds, showBetas, choices.build)}
      />
      {#if hasHiddenBetas(choices.builds)}
        <label class="toggle reveal">
          <input type="checkbox" bind:checked={showBetas}>
          <span>{t("create.loaderBetas")}</span>
        </label>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .placeholder {
    display: flex;
    align-items: center;
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text-muted);
    font-size: 14px;
  }

  .toggles,
  .failure {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 20px;
  }

  .loaders :global(label) {
    flex: 1;
    padding-inline: 5px;
  }

  .failure {
    color: var(--danger-text);
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--text-muted);
  }
</style>
