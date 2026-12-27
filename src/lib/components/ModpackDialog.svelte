<script lang="ts">
  import type { Instance, PackVersion, Source } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { library, updatePack } from "#lib/state/instances.svelte.ts";
  import { ModpackVersions } from "#lib/state/modpacks.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import Select from "./Select.svelte";

  let {
    open = $bindable(),
    source,
    projectId,
    title,
    instances = [],
    gameVersion = "",
  }: {
    open: boolean;
    source: Source;
    projectId: string;
    title: string;
    /** Instances of this pack to update. Leave empty to install a new instance. */
    instances?: Instance[];
    /** Use the catalog's game version filter as the first choice for a new install. */
    gameVersion?: string;
  } = $props();

  let instanceId = $state("");
  let showBetas = $state(false);
  let working = $state(false);
  let error = $state<string | null>(null);

  const updating = $derived(instances.length > 0);
  const choices = $derived(
    open ? new ModpackVersions(source, projectId, updating ? "" : gameVersion) : null,
  );
  const versions = $derived(choices?.items);
  const versionId = $derived(choices?.selected?.id);
  const target = $derived(instances.find((instance) => instance.id === instanceId) ?? null);
  const current = $derived(target?.pack?.versionId ?? null);
  const canSubmit = $derived(
    !working && !!versionId && (!updating || (!!target && versionId !== current)),
  );
  const shown = $derived(
    (versions ?? []).filter((version) => showBetas || version.release || version.id === versionId),
  );
  const options = $derived(shown.map((version) => ({ value: version.id, label: label(version) })));
  const instanceOptions = $derived(
    instances.map((instance) => ({
      value: instance.id,
      label: `${instance.name} · ${instance.pack?.versionName ?? ""}`,
    })),
  );

  $effect(() => {
    const request = choices;
    if (!request) return;
    working = false;
    showBetas = false;
    error = null;
    instanceId = instances[0]?.id ?? "";
    void request.load();
  });

  function label(version: PackVersion): string {
    const parts = [version.name];
    if (version.gameVersions.length > 0) {
      parts.push(version.gameVersions.join(", "));
    }
    if (version.published) {
      parts.push(new Date(version.published).toLocaleDateString(locale()));
    }
    if (version.id === current) {
      parts.push(t("modpacks.current"));
    }
    return parts.join(" · ");
  }

  async function submit() {
    const request = choices;
    const selected = request?.selected;
    if (!selected || !canSubmit) return;
    error = null;
    if (!updating) {
      open = false;
      void library.imports.fromCatalog(source, projectId, selected.id, title);
      return;
    }
    if (!target) {
      return;
    }
    working = true;
    try {
      const result = await updatePack(target, selected.id);
      if (request !== choices || !result) return;
      if (result.modsLeftBehind) {
        error = t("modpacks.modsLeftBehind");
      } else {
        open = false;
      }
    } catch (err) {
      if (request === choices) error = describeError(err);
    } finally {
      if (request === choices) working = false;
    }
  }
</script>

<Dialog
  bind:open
  title={t(updating ? "modpacks.updateTitle" : "modpacks.installTitle", { title })}
  width={480}
  onsubmit={submit}
>
  {#if updating && instances.length > 1}
    <div class="form-field">
      <span>{t("modpacks.instance")}</span>
      <Select bind:value={instanceId} options={instanceOptions} />
    </div>
  {/if}

  <div class="form-field">
    <span>{t("modpacks.version")}</span>
    {#if choices?.error}
      <p class="error" role="alert">{choices.error}</p>
      <button type="button" class="pill-button" onclick={() => choices?.load()}>
        {t("account.retry")}
      </button>
    {:else if !versions}
      <div class="placeholder">{t("modpacks.loadingVersions")}</div>
    {:else if versions.length === 0}
      <p class="muted">{t("modpacks.noVersions")}</p>
    {:else if choices}
      <Select bind:value={choices.value} {options} />
      {#if versions.some((version) => !version.release)}
        <label class="toggle">
          <input type="checkbox" bind:checked={showBetas}>
          <span>{t("modpacks.betas")}</span>
        </label>
      {/if}
    {/if}
  </div>

  {#if updating}
    <p class="muted">{t("modpacks.updateHint")}</p>
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => (open = false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={!canSubmit}>
      {working ? t("updates.working") : updating ? t("modpacks.update") : t("modpacks.install")}
    </button>
  {/snippet}
</Dialog>

<style>
  .placeholder,
  .muted {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
  }

  .error {
    margin: 0;
    color: var(--danger);
  }
</style>
