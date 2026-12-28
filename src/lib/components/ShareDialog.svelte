<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, type Instance, type PackFormat } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { type MessageKey, t } from "#lib/i18n/index.svelte.ts";
  import { canExportPack, packSaveOptions } from "#lib/pack-file.ts";
  import { catalogs } from "#lib/state/catalogs.svelte.ts";
  import { toast } from "#lib/state/toasts.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import Segmented from "./Segmented.svelte";

  let { instance, open = $bindable() }: { instance: Instance; open: boolean } = $props();

  const FOLDERS: { name: string; label: MessageKey }[] = [
    { name: "config", label: "instance.shareConfig" },
    { name: "resourcepacks", label: "instance.shareResourcepacks" },
    { name: "shaderpacks", label: "instance.shareShaderpacks" },
  ];

  let format = $state<PackFormat>("mrpack");
  let selected = $state(["config"]);
  let saving = $state(false);
  let error = $state<string | null>(null);

  function setOpen(value: boolean) {
    open = value;
    error = null;
  }

  async function share() {
    if (saving || !canExportPack(instance.loader)) return;
    saving = true;
    error = null;
    const target = instance;
    const kind = format;
    const folders = $state.snapshot(selected);
    try {
      const path = await save(packSaveOptions(target.name, kind));
      if (!path || !open) return;
      if (instance.id !== target.id || instance.createdAt !== target.createdAt) {
        error = t("errors.unknownInstance");
        return;
      }
      if (!canExportPack(instance.loader)) {
        error = t("errors.unsupportedLoader");
        return;
      }
      await api.exportPack(target, path, folders, kind);
      setOpen(false);
      toast({
        kind: "success",
        title: t("instance.shareDone"),
        body: path.split(/[\\/]/).at(-1) || target.name,
      });
    } catch (err) {
      error = describeError(err);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog
  bind:open={() => open, setOpen}
  title={t("instance.shareTitle")}
  busy={saving}
  onsubmit={share}
>
  <div class="formats">
    {#if catalogs.curseforge}
      <Segmented
        bind:value={format}
        options={[
          { value: "mrpack", label: "Modrinth .mrpack" },
          { value: "curseforge", label: "CurseForge .zip" },
        ]}
        name="share-format"
        label={t("instance.shareFormat")}
      />
    {:else}
      <strong>Modrinth .mrpack</strong>
    {/if}
    <p class="hint">
      {format === "mrpack" ? t("instance.shareHint") : t("instance.shareZipHint")}
    </p>
  </div>

  <fieldset class="folders">
    <legend>{t("instance.shareContents")}</legend>
    {#each FOLDERS as folder (folder.name)}
      <label class="toggle">
        <input type="checkbox" value={folder.name} bind:group={selected}>
        <span>{t(folder.label)}</span>
      </label>
    {/each}
    <p class="hint">{t("instance.sharePrivacy")}</p>
  </fieldset>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    <button type="button" onclick={() => setOpen(false)}>{t("create.cancel")}</button>
    <button type="submit" class="primary" disabled={!canExportPack(instance.loader)}>
      {saving ? t("instance.shareSaving") : t("instance.shareSave")}
    </button>
  {/snippet}
</Dialog>

<style>
  .formats :global(label) {
    flex: 1;
    padding-inline: 6px;
  }

  .folders {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    margin-bottom: 6px;
    font-weight: 600;
    line-height: 1.4;
    text-wrap: balance;
  }

  .toggle {
    min-height: 32px;
    cursor: pointer;
  }

  .toggle input {
    width: 16px;
    height: 16px;
    margin: 0;
  }

  .hint {
    margin: 8px 0 0;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.4;
    text-wrap: pretty;
  }

  .error {
    margin: 0;
    color: var(--danger-text);
    font-size: 13px;
  }
</style>
