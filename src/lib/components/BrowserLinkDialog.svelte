<script lang="ts">
  import { browserLink } from "#lib/external-links.svelte.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import Dialog from "./Dialog.svelte";

  const address = $derived(browserLink.issue?.address);
  let input = $state<HTMLInputElement>();
  let copyState = $state<"idle" | "copied" | "failed">("idle");

  function close() {
    browserLink.issue = undefined;
    copyState = "idle";
  }

  async function copy() {
    const issue = browserLink.issue;
    if (!issue?.address) return;
    try {
      await navigator.clipboard.writeText(issue.address);
      if (browserLink.issue === issue) copyState = "copied";
    } catch {
      if (browserLink.issue !== issue) return;
      input?.focus();
      input?.select();
      copyState = "failed";
    }
  }
</script>

<Dialog
  bind:open={() => !!browserLink.issue, close}
  title={t("links.failed")}
  onsubmit={close}
  width={470}
>
  {#if address}
    <p>{t("links.help")}</p>
    <input
      bind:this={input}
      aria-label={t("links.address")}
      type="text"
      readonly
      spellcheck="false"
      value={address}
      dir="ltr"
      onfocus={(event) => event.currentTarget.select()}
    >
    {#if copyState === "failed"}
      <p role="alert">{t("links.copyFailed")}</p>
    {/if}
  {:else}
    <p>{t("links.unsupported")}</p>
  {/if}
  {#snippet actions()}
    <button type="submit">{t("window.close")}</button>
    {#if address}
      <button type="button" class="primary" onclick={copy}>
        <span aria-live="polite">{copyState === "copied" ? t("logs.copied") : t("logs.copy")}</span>
      </button>
    {/if}
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--text-2);
    font-size: 14px;
    line-height: 1.5;
  }

  input {
    width: 100%;
    min-width: 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    font:
      13px / 1.5 "Cascadia Mono",
      Consolas,
      monospace;
    color: var(--text);
    background: var(--field);
    user-select: text;
  }
</style>
