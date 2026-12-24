<script lang="ts">
  import { api, type Instance } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { filesBusy } from "#lib/state/instances.svelte.ts";
  import { finishVersionChange } from "#lib/state/version-change.ts";
  import { VersionChoices } from "#lib/state/version-choices.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import VersionFields from "./VersionFields.svelte";

  let { instance, open = $bindable() }: { instance: Instance; open: boolean } = $props();

  let choices = $state.raw(new VersionChoices());
  let applying = $state(false);
  let error = $state("");
  let updatePacks = $state(true);
  let updateShaders = $state(true);
  let download = $state(true);
  const change = $derived(choices.preview);

  $effect(() => {
    if (!open) return;
    error = "";
    const next = new VersionChoices(instance);
    choices = next;
    void next.load();
  });

  async function apply() {
    const target = choices.target;
    if (!target || choices.unchanged || choices.checking || applying || filesBusy(instance.id))
      return;
    error = "";
    if (!change) {
      await choices.check();
      return;
    }
    applying = true;
    try {
      const options = { updatePacks, updateShaders, download };
      const changed = await api.changeVersion(instance, target.version, target.loader);
      open = false;
      void finishVersionChange(changed, options);
    } catch (err) {
      error = describeError(err);
    } finally {
      applying = false;
    }
  }
</script>

<Dialog bind:open title={t("changeVersion.title")} width={480} onsubmit={apply} busy={applying}>
  <VersionFields {choices} />
  {#if change}
    {#if change.updated.length > 0}
      <section>
        <h3>{t("changeVersion.updated", { count: change.updated.length })}</h3>
        <ul {@attach scrollFade}>
          {#each change.updated as update (update.fileName)}
            <li>{update.title} <span class="muted">→ {update.to}</span></li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if change.incompatible.length > 0}
      <section>
        <h3 class="warn">
          {t("changeVersion.incompatible", { count: change.incompatible.length })}
        </h3>
        <p class="muted">{t("changeVersion.incompatibleHint")}</p>
        <ul {@attach scrollFade}>
          {#each change.incompatible as title, index (index)}
            <li>{title}</li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if change.unknown.length > 0}
      <section>
        <h3>{t("changeVersion.unknown", { count: change.unknown.length })}</h3>
        <ul {@attach scrollFade}>
          {#each change.unknown as title, index (index)}
            <li>{title}</li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if change.updated.length + change.incompatible.length + change.unknown.length === 0}
      <p class="muted">{t("changeVersion.nothing")}</p>
    {/if}
    <section class="also">
      <h3>{t("changeVersion.also")}</h3>
      <label class="toggle">
        <input type="checkbox" bind:checked={updatePacks}>
        <span>{t("changeVersion.alsoPacks")}</span>
      </label>
      {#if instance.loader}
        <label class="toggle">
          <input type="checkbox" bind:checked={updateShaders}>
          <span>{t("changeVersion.alsoShaders")}</span>
        </label>
      {/if}
      <label class="toggle">
        <input type="checkbox" bind:checked={download}>
        <span>{t("changeVersion.alsoDownload")}</span>
      </label>
    </section>
  {/if}

  {#if error || choices.checkError}
    <p class="error" role="alert">{error || choices.checkError}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => (open = false)}>{t("create.cancel")}</button>
    <button
      type="submit"
      class="primary"
      disabled={!choices.target ||
        choices.unchanged ||
        choices.checking ||
        applying ||
        filesBusy(instance.id)}
    >
      {applying || choices.checking
        ? t("changeVersion.working")
        : change
          ? t("changeVersion.apply")
          : t("changeVersion.check")}
    </button>
  {/snippet}
</Dialog>

<style>
  h3 {
    margin: 0 0 6px;
    font-size: 13px;
  }

  .also {
    display: grid;
    gap: 6px;
  }

  .also h3 {
    margin: 0;
  }

  .warn {
    color: var(--danger-text);
  }

  ul {
    display: grid;
    gap: 2px;
    max-height: 160px;
    margin: 0;
    padding-left: 18px;
    overflow-y: auto;
    font-size: 13px;
  }

  p {
    margin: 0 0 6px;
    font-size: 12px;
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger-text);
  }
</style>
