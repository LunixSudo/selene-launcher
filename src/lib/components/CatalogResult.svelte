<script lang="ts">
  import type { Snippet } from "svelte";
  import type { CatalogHit } from "#lib/api.ts";
  import { openExternal } from "#lib/external-links.svelte.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { imageReady } from "#lib/list-motion.ts";

  let {
    hit,
    downloads,
    onshow,
    children,
  }: {
    hit: CatalogHit;
    downloads: string;
    onshow?: () => void;
    children: Snippet;
  } = $props();
</script>

<li>
  <span class="icon" aria-hidden="true">
    {Array.from(hit.title)[0]}
    {#if hit.iconUrl}
      {#key hit.iconUrl}
        <img
          class="fade-image"
          src={hit.iconUrl}
          alt=""
          loading="lazy"
          onload={imageReady}
          onerror={(event) => event.currentTarget.setAttribute("hidden", "")}
        >
      {/key}
    {/if}
  </span>
  <div class="info">
    <div class="title">
      {#if onshow}
        <button type="button" class="name" onclick={onshow}>{hit.title}</button>
      {:else}
        <strong>{hit.title}</strong>
      {/if}
      {#if hit.author}
        <span>{hit.author}</span>
      {/if}
    </div>
    {#if hit.description}
      <p>{hit.description}</p>
    {/if}
    <div class="meta">
      {t("instance.downloads", { count: downloads })}
      <button
        type="button"
        aria-label={`${t("instance.openPage")} · ${hit.title}`}
        onclick={() => openExternal(hit.pageUrl)}
      >
        {t("instance.openPage")}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 12l8-8M5 4h7v7" /></svg>
      </button>
    </div>
  </div>
  <div class="actions">
    {@render children()}
  </div>
</li>

<style>
  li {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 14px 16px;
    overflow-wrap: anywhere;
    content-visibility: auto;
    /* Estimate one line of description until the browser has measured this row. */
    contain-intrinsic-block-size: auto 64px;
  }

  li:not(:first-child) {
    border-top: 1px solid var(--border);
  }

  .icon {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 54px;
    height: 54px;
    border-radius: 12px;
    background: var(--field);
    color: var(--text-2);
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: var(--display-weight);
    text-transform: uppercase;
  }

  .icon:has(img:not([hidden])) {
    color: transparent;
  }

  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    background: var(--surface-solid);
    object-fit: cover;
  }

  .info {
    display: grid;
    flex: 1;
    gap: 3px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 12.5px;
  }

  .title,
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }

  button {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent-fg);
    font: inherit;
    text-align: left;
  }

  strong,
  .name {
    color: var(--text);
    font-size: 16px;
    font-weight: 800;
  }

  button:hover {
    color: var(--accent-fg);
    text-decoration: underline;
  }

  p {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--text-2);
    font-size: 13.5px;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  svg {
    width: 13px;
    height: 13px;
    vertical-align: middle;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
  }

  .actions {
    display: grid;
    flex: none;
    gap: 6px;
    max-width: 30%;
  }

  .actions > :global(button) {
    min-width: 104px;
    min-height: 34px;
    padding: 4px 14px;
    border: none;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-weight: 750;
    transition:
      background 140ms var(--ease),
      color 140ms var(--ease),
      scale 240ms var(--spring);
  }

  .actions > :global(button:disabled) {
    opacity: 0.7;
  }

  .actions > :global(button:hover:enabled) {
    background: var(--accent);
    color: var(--accent-text);
  }

  .actions > :global(button:active:enabled) {
    scale: 0.96;
  }
</style>
