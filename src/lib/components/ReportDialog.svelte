<script lang="ts">
  import { tick } from "svelte";
  import { api, type ReportDraft } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import Dialog from "./Dialog.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  let { open = $bindable(), instanceId: preset = "" }: { open: boolean; instanceId?: string } =
    $props();

  const instanceField = $props.id();

  let description = $state("");
  let chosenId = $state<string | null>(null);
  let withLog = $state(false);
  let working = $state(false);
  let draft = $state.raw<ReportDraft | null>(null);
  let section = $state<"details" | "log">("details");
  let opened = $state(false);
  let error = $state<string | null>(null);
  let editor = $state<HTMLTextAreaElement>();
  let preview = $state<HTMLElement>();

  const options = $derived([
    { value: "", label: t("report.noInstance") },
    ...library.instances.map((instance) => ({ value: instance.id, label: instance.name })),
  ]);

  function game() {
    const instance = library.byId.get(chosenId ?? preset);
    if (!instance) return "";
    const { version, loader } = instance;
    return loader ? `${version}, ${loader.loader} ${loader.version}` : version;
  }

  function setOpen(value: boolean) {
    open = value;
    if (value) return;
    chosenId = null;
    withLog = false;
    draft = null;
    opened = false;
    error = null;
  }

  async function edit() {
    draft = null;
    error = null;
    await tick();
    editor?.focus();
  }

  async function submit() {
    if (working || opened || !description.trim()) return;
    working = true;
    error = null;
    try {
      if (draft) {
        await api.reportProblem(draft);
        opened = true;
        description = "";
      } else {
        section = "details";
        draft = await api.previewReport(description, game(), withLog);
        await tick();
        preview?.focus();
      }
    } catch (err) {
      error = describeError(err);
    } finally {
      working = false;
    }
  }
</script>

<Dialog
  bind:open={() => open, setOpen}
  title={draft && !opened ? t("report.preview") : t("report.title")}
  width={540}
  busy={working}
  onsubmit={submit}
>
  {#if opened}
    <p class="confirmed" role="status">{withLog ? t("report.sentWithLog") : t("report.sent")}</p>
  {:else if draft}
    {#if draft.log}
      <div class="tabs">
        <Segmented
          bind:value={section}
          name="report-section"
          label={t("report.preview")}
          options={[
            { value: "details", label: t("report.details") },
            { value: "log", label: t("report.excerpt") },
          ]}
        />
      </div>
    {:else if draft.log === ""}
      <p class="muted">{t("report.noRoom")}</p>
    {/if}
    {#key section}
      <section
        class={["preview", { tabbed: draft.log }]}
        aria-label={section === "log" ? t("report.excerpt") : t("report.details")}
        bind:this={preview}
        {@attach scrollFade}
      >
        {#if section === "log" && draft.log}
          <pre>{draft.log}</pre>
        {:else}
          <p class="description">{draft.description}</p>
          <dl>
            <dt>Selene</dt>
            <dd>{draft.version}</dd>
            {#if draft.game}
              <dt>Minecraft</dt>
              <dd>{draft.game}</dd>
            {/if}
            <dt>{t("report.system")}</dt>
            <dd>{draft.system}</dd>
          </dl>
        {/if}
      </section>
    {/key}
    <p class="muted">{t("report.disclosure")}</p>
  {:else}
    <label class="form-field">
      <span>{t("report.what")}</span>
      <textarea
        bind:this={editor}
        bind:value={description}
        rows="5"
        placeholder={t("report.whatHint")}
      ></textarea>
    </label>
    {#if library.instances.length > 0}
      <div class="form-field">
        <label for={instanceField}>{t("report.instance")}</label>
        <Select
          id={instanceField}
          bind:value={() => chosenId ?? preset, (id) => (chosenId = id)}
          {options}
        />
      </div>
    {/if}
    <label class="toggle">
      <input type="checkbox" bind:checked={withLog}>
      <span>{t("report.withLog")}</span>
    </label>
    <p class="muted">{withLog ? t("report.logHint") : t("report.hint")}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#snippet actions()}
    {#if opened}
      <button type="button" class="primary" onclick={() => setOpen(false)}>
        {t("report.done")}
      </button>
    {:else if draft}
      <button type="button" onclick={edit}>{t("report.edit")}</button>
      <button
        type="submit"
        class="primary"
        onclick={(event) => {
          if (event.detail > 1) event.preventDefault();
        }}
      >
        {t("report.open")}
      </button>
    {:else}
      <button type="button" onclick={() => setOpen(false)}>{t("create.cancel")}</button>
      <button type="submit" class="primary" disabled={!description.trim()}>
        {t("report.review")}
      </button>
    {/if}
  {/snippet}
</Dialog>

<style>
  textarea,
  .preview {
    min-height: 108px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 14px;
    line-height: 1.45;
    user-select: text;
  }

  textarea {
    resize: vertical;
    max-height: 30dvh;
  }

  .tabs {
    display: flex;
  }

  .tabbed {
    height: min(34dvh, 336px);
  }

  .preview {
    max-height: min(42dvh, 360px);
    overflow: auto;
  }

  p,
  dd,
  pre {
    margin: 0;
  }

  .description,
  pre {
    white-space: pre-wrap;
  }

  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 5px 14px;
    margin: 12px 0 0;
    padding-top: 12px;
    border-top: 1px solid var(--border);
    font-size: 13px;
  }

  dt,
  .muted {
    color: var(--text-muted);
  }

  pre {
    font:
      12px / 1.5 Consolas,
      monospace;
  }

  .muted {
    font-size: 13px;
    line-height: 1.5;
  }

  .error {
    color: var(--danger);
  }
</style>
