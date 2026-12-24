<script lang="ts">
  import { tick } from "svelte";
  import { api, type Instance } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { openExternal } from "#lib/external-links.svelte.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import Dialog from "./Dialog.svelte";

  let { instanceId }: { instanceId?: string } = $props();

  let open = $state(false);
  let error = $state("");
  const packs = $derived(
    instanceId
      ? library.manualPacks.filter(({ instance }) => instance.id === instanceId)
      : library.manualPacks,
  );
  const count = $derived(packs.reduce((total, pack) => total + pack.files.length, 0));
  const label = $derived(`${t("install.manual")} · ${count}`);

  async function dismiss(instance: Instance) {
    if (packs.length === 1) {
      open = false;
      await tick();
    }
    library.dismissDownloads(instance);
  }

  async function visit(openTarget: () => Promise<void>) {
    error = "";
    try {
      await openTarget();
    } catch (reason) {
      error = describeError(reason);
    }
  }
</script>

{#if count}
  <button
    class={["downloads", { round: instanceId, "pill-button": !instanceId }]}
    type="button"
    aria-haspopup="dialog"
    aria-label={label}
    {@attach overflowTooltip(label, "span")}
    onclick={() => {
      error = "";
      open = true;
    }}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 16 19 5M10 5h9v9M5 8v11h11" /></svg>
    {#if !instanceId}
      <span>{t("install.manual")}</span>
    {/if}
    <strong>{count}</strong>
  </button>

  <Dialog bind:open title={t("install.manual")} width={490} onsubmit={() => (open = false)}>
    <p>{t("instance.manualPackDownload")}</p>
    <div class="packs" {@attach scrollFade}>
      {#each packs as { instance, files } (instance.id)}
        <section>
          <div class="heading">
            <h3>{instance.name}</h3>
            <button
              type="button"
              class="pill-button"
              onclick={() => visit(() => api.openInstanceFolder(instance.id))}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.folder} /></svg>
              {t("instances.openFolder")}
            </button>
          </div>
          <ul>
            {#each files as file (file.url)}
              <li>
                <button
                  type="button"
                  class="file"
                  onclick={() => visit(() => openExternal(file.url))}
                >
                  <span>{file.title}</span>
                  {#if file.folder}
                    <code>{file.folder}</code>
                  {/if}
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M5 19 18 6M8 6h10v10" />
                  </svg>
                </button>
              </li>
            {/each}
          </ul>
          <button type="button" class="hide" onclick={() => dismiss(instance)}>
            {t("install.hideFiles")}
          </button>
        </section>
      {/each}
    </div>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#snippet actions()}
      <button type="submit" class="primary">{t("project.close")}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .downloads {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: var(--round-size, 40px);
    background: var(--accent-soft);
    color: var(--accent-fg);
  }

  .downloads strong {
    min-width: 20px;
    padding-inline: 5px;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 12px;
    line-height: 20px;
  }

  .round strong {
    position: absolute;
    top: -4px;
    right: -5px;
    font-size: 11px;
  }

  svg {
    width: 18px;
    height: 18px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.8;
  }

  h3,
  p,
  ul {
    margin: 0;
  }

  p {
    color: var(--text-2);
    line-height: 1.45;
  }

  .packs {
    max-height: 44vh;
    overflow-y: auto;
  }

  section {
    padding: 10px 4px;
    border-block-start: 1px solid var(--border);
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  h3 {
    font-size: 15px;
  }

  .heading button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  ul {
    padding: 6px 0;
    list-style: none;
  }

  .file,
  .hide {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 7px 0;
    border: 0;
    background: none;
    color: var(--accent-fg);
    text-align: left;
    overflow-wrap: anywhere;
  }

  .file span {
    flex: 1;
    min-width: 0;
  }

  code {
    max-width: 38%;
    padding: 3px 6px;
    background: var(--field);
    border-radius: 5px;
    color: var(--text-2);
    font-size: 12px;
  }

  .hide {
    width: fit-content;
    color: var(--text-2);
    font-size: 13px;
  }

  .file:hover,
  .hide:hover {
    text-decoration: underline;
  }

  .error {
    color: var(--danger-text);
  }

  @container home (width < 790px) {
    .downloads span {
      display: none;
    }
  }
</style>
