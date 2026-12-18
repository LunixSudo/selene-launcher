<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import {
    type ResourcePackOptions,
    ServerResourcePack,
  } from "#lib/state/server-resource-pack.svelte.ts";

  let props: ResourcePackOptions = $props();
  const pack = new ServerResourcePack(() => props);
</script>

<details
  class="panel"
  ontoggle={(e) => {
    if (e.currentTarget.open) pack.loadIfNeeded();
  }}
>
  <summary>{s("pack")}</summary>
  <form
    onsubmit={(event) => {
      event.preventDefault();
      void pack.save();
    }}
    oninput={() => (pack.saved = false)}
  >
    <label class="form-field">
      <span>{s("packUrl")}</span>
      <input
        type="url"
        bind:value={pack.url}
        placeholder="https://example.org/pack.zip"
        disabled={pack.disabled}
      >
    </label>
    <label class="form-field">
      <span>SHA-1</span>
      <input
        bind:value={pack.sha1}
        pattern={"[A-Fa-f0-9]{40}"}
        maxlength="40"
        spellcheck="false"
        disabled={!pack.url || pack.disabled}
      >
    </label>
    <label class="toggle">
      <input
        type="checkbox"
        bind:checked={pack.required}
        disabled={!pack.url || pack.disabled || !pack.supportsRequired}
      >{s("packRequired")}
    </label>
    <div class="actions">
      <button class="pill-button" type="submit" disabled={pack.disabled}>
        {t("servers.save")}
      </button>
      {#if pack.error}
        <button class="pill-button" type="button" disabled={pack.busy} onclick={() => pack.read()}>
          {t("servers.reload")}
        </button>
      {/if}
      {#if pack.saved}
        <span role="status">{s("packSaved")}</span>
      {/if}
    </div>
    {#if pack.error}
      <p role="alert">{pack.error}</p>
    {/if}
  </form>
</details>

<style>
  details {
    display: block;
  }
  summary {
    cursor: pointer;
    padding: 16px 20px;
    font-weight: 750;
  }
  summary:focus-visible {
    outline-offset: -4px;
    border-radius: var(--radius-lg);
  }
  form {
    display: grid;
    gap: 12px;
    padding: 0 20px 18px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  p {
    margin: 0;
    color: var(--danger-text);
    overflow-wrap: anywhere;
  }
</style>
