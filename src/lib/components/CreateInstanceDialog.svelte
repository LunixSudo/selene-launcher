<script lang="ts">
  import { availableName } from "#lib/available-name.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { createInstance, library } from "#lib/state/instances.svelte.ts";
  import { VersionChoices } from "#lib/state/version-choices.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import NameField from "./NameField.svelte";
  import VersionFields from "./VersionFields.svelte";

  let { open = $bindable() }: { open: boolean } = $props();
  let choices = $state.raw(new VersionChoices());
  let name = $state("");
  let error = $state("");
  let submitting = $state(false);
  const requested = $derived.by(() => {
    if (name.trim()) return name.trim();
    const target = choices.target;
    if (!target) return "";
    return target.loader
      ? `${LOADER_NAMES[target.loader.loader]} ${target.version}`
      : target.version;
  });
  const resolved = $derived(open ? availableName(requested, library.instances) : "");

  $effect(() => {
    if (!open) return;
    error = "";
    const next = new VersionChoices();
    choices = next;
    void next.load();
  });

  async function submit() {
    const target = choices.target;
    if (!target || submitting) return;
    const { version, loader } = target;
    submitting = true;
    error = "";
    try {
      await createInstance(resolved, version, loader);
      name = "";
      open = false;
    } catch (err) {
      error = describeError(err);
    } finally {
      submitting = false;
    }
  }
</script>

<Dialog bind:open title={t("create.title")} width={486} onsubmit={submit} busy={submitting}>
  <NameField
    label={t("create.name")}
    {requested}
    {resolved}
    bind:value={name}
    placeholder={t("create.namePlaceholder")}
  />

  <VersionFields {choices} />
  {#if error}
    <p role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => (open = false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={!choices.target || submitting}>
      {t("create.submit")}
    </button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--danger-text);
    font-size: 13px;
  }
</style>
