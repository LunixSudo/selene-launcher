<script lang="ts">
  import { slide } from "svelte/transition";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import type { SuggestionAction } from "#lib/local-servers.ts";
  import type { ServerDetails } from "#lib/state/servers-details.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import Dialog from "./Dialog.svelte";

  let { details, busy }: { details: ServerDetails; busy: boolean } = $props();
  const id = $props.id();
  const paper = $derived(details.paper);
  const checked = $derived(!!details.paperScheduled || (!details.paperAction && paper.automatic));
  const required = $derived(details.paperAction === "enable" ? "paperDisabled" : "paperRequired");
  const hint = $derived.by(() => {
    if (details.paperIssue) return details.paperIssue;
    if (details.paperScheduled) return "paperScheduled";
    if (details.paperAction) return required;
    if (paper.automatic && paper.session === undefined) return "paperWaiting";
    return paper.automatic ? "paperAutoActive" : "paperAutoHint";
  });
  let open = $state(false);
  let requested = $state.raw<{ action: SuggestionAction; defer: boolean }>();

  const confirmLabel = $derived(
    requested?.defer
      ? "paperSchedule"
      : requested?.action === "enable"
        ? "paperEnable"
        : "paperInstallNow",
  );
  const stale = $derived(
    !requested || requested.action !== details.paperAction || requested.defer !== details.running,
  );

  function change(event: Event & { currentTarget: HTMLInputElement }) {
    if (event.currentTarget.checked && details.paperAction) {
      requested = { action: details.paperAction, defer: details.running };
      open = true;
    } else {
      details.setPaperAutomatic(event.currentTarget.checked);
    }
    event.currentTarget.checked = checked;
  }

  async function confirm() {
    if (!requested) return;
    await details.confirmPaper(requested.action, requested.defer);
    open = false;
  }
</script>

{#if details.paperReady || details.paperScheduled || details.paperIssue}
  <div class="paper-mode" transition:slide={{ duration: motionEnabled() ? 190 : 0 }}>
    <label>
      <input
        class="switch"
        type="checkbox"
        {checked}
        disabled={busy && !checked}
        aria-describedby={id}
        onchange={change}
      >
      {s("paperAuto")}
    </label>
    <span {id} role="status" class={{ issue: !!details.paperIssue }}>{s(hint)}</span>
  </div>
{/if}

{#if requested}
  <Dialog
    bind:open
    title={s(requested.action === "enable" ? "paperDisabled" : "paperRequired")}
    width={460}
    {busy}
    onsubmit={confirm}
  >
    {#if requested.action === "install"}
      <p>{s("paperIncluded")}</p>
    {/if}
    {#if requested.defer}
      <p>{s("paperLater")}</p>
    {/if}
    <p>{s("paperAutoHint")}</p>
    {#snippet actions()}
      <button type="button" class="quiet" onclick={() => (open = false)}>
        {t("create.cancel")}
      </button>
      <button type="submit" class="primary" disabled={stale}>
        {s(confirmLabel)}
      </button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .paper-mode,
  .paper-mode label {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .paper-mode {
    flex-wrap: wrap;
    gap: 6px 14px;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.4;
  }
  .paper-mode label {
    color: var(--text);
    cursor: pointer;
    font-weight: 650;
  }
  .paper-mode span {
    flex: 1 1 280px;
  }
  .issue {
    color: var(--danger);
  }
  p {
    margin: 0;
    line-height: 1.5;
    color: var(--text-2);
  }
</style>
