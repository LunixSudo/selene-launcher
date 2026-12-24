<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, tick } from "svelte";
  import logo from "#lib/assets/logo.png";
  import { openModal } from "#lib/dialog.ts";
  import { externalLinks } from "#lib/external-links.svelte.ts";
  import { CHECKED_LOCALES, LANGUAGES, locale, t } from "#lib/i18n/index.svelte.ts";
  import { renderMarkup } from "#lib/markup.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import type { Privacy } from "#lib/state/privacy.svelte.ts";
  import privacyEn from "../../../PRIVACY.md?raw";
  import privacyRu from "../../../PRIVACY.ru.md?raw";
  import Segmented from "./Segmented.svelte";

  let { privacy }: { privacy: Privacy } = $props();

  const titleId = $props.id();
  const HEADING_INSET = 32;
  const languages = LANGUAGES.filter(({ value }) => CHECKED_LOCALES.includes(value));
  let dialog: HTMLDialogElement;
  let retry = $state<HTMLButtonElement>();
  let article = $state<HTMLElement>();
  let language = $state(locale() === "ru" ? "ru" : "en");
  let current = $state(0);
  const readFailed = $derived(privacy.phase === "readFailed");
  const saving = $derived(privacy.phase === "saving");
  const policy = $derived(renderMarkup(language === "ru" ? privacyRu : privacyEn, "markdown"));
  const headings = $derived(Array.from(article?.querySelectorAll("h2") ?? []));
  const chapters = $derived([
    language === "ru" ? "Коротко" : "In short",
    ...headings.map((heading) => heading.textContent),
  ]);

  function jump(index: number) {
    if (!article) return;
    current = index;
    article.scrollTop = Math.max(0, (headings[index - 1]?.offsetTop ?? 0) - HEADING_INSET);
  }

  function locate() {
    if (!article) return;
    const top = article.scrollTop + HEADING_INSET;
    if (article.scrollTop + article.clientHeight >= article.scrollHeight - 1) {
      // The final sections can fit on screen together.
      if ((headings[current - 1]?.offsetTop ?? 0) < top - 1) current = headings.length;
    } else {
      current = headings.findLastIndex((heading) => heading.offsetTop <= top + 1) + 1;
    }
  }

  async function changeLanguage(value: string) {
    const index = current;
    language = value;
    await tick();
    jump(index);
  }

  onMount(() => {
    const modal = dialog;
    openModal(modal);
    (retry ?? article)?.focus();
    return () => modal.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={titleId}
  aria-busy={saving}
  class={{ compact: readFailed }}
  closedby="none"
  oncancel={(event) => event.preventDefault()}
>
  <h2 id={titleId}><img src={logo} alt="Selene" width="28" height="28">{t("privacy.title")}</h2>
  {#if readFailed}
    <p role="alert">{t("privacy.readFailed")}</p>
  {:else}
    <p class="lead">
      {privacy.updated ? t("privacy.updated") : t("privacy.lead")}
      {#if privacy.phase === "saveFailed"}
        <span role="alert">{t("privacy.saveFailed")}</span>
      {/if}
    </p>
    <div class="document" lang={language}>
      <nav aria-labelledby={titleId}>
        {#each chapters as title, i (i)}
          <button
            type="button"
            aria-current={i === current ? "location" : undefined}
            onclick={() => {
              jump(i);
              article?.focus({ preventScroll: true });
            }}
          >
            {title}
          </button>
        {/each}
      </nav>
      {#key language}
        <section
          bind:this={article}
          class="policy"
          lang={language}
          aria-labelledby={titleId}
          tabindex="-1"
          onscroll={locate}
          {@attach externalLinks}
          {@attach scrollFade}
        >
          {@html policy}
        </section>
      {/key}
    </div>
  {/if}
  <div class="actions">
    {#if !readFailed}
      <Segmented
        name="policy-language"
        label={t("welcome.language")}
        options={languages}
        bind:value={() => language, changeLanguage}
      />
    {/if}
    <button
      type="button"
      class="pill-button"
      disabled={saving}
      onclick={() => getCurrentWindow().close()}
    >
      {readFailed ? t("window.close") : t("privacy.decline")}
    </button>
    {#if readFailed}
      <button
        bind:this={retry}
        type="button"
        class="pill-button primary"
        onclick={() => privacy.check()}
      >
        {t("account.retry")}
      </button>
    {:else}
      <button
        type="button"
        class="pill-button primary"
        disabled={saving}
        onclick={() => privacy.accept()}
      >
        {t("privacy.accept")}
      </button>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    display: none;
    width: min(920px, 100vw - 64px);
    max-height: calc(100dvh - 48px);
    padding: 21px 24px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    color: var(--text);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.24);
  }

  dialog.compact {
    width: min(480px, 100vw - 64px);
  }

  dialog[open] {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr) auto;
    gap: 14px;
  }

  h2 {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-family: var(--font-display);
    font-size: 20px;
    font-weight: var(--display-weight);
  }

  .lead {
    margin: -6px 0 0;
    color: var(--text-2);
    font-size: 13px;
  }

  [role="alert"] {
    display: block;
    margin: 4px 0 0;
    color: var(--danger-text);
    font-size: 14px;
  }

  .document {
    display: grid;
    grid-template-columns: 198px minmax(0, 1fr);
    gap: 14px;
    min-height: 0;
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
  }

  nav button {
    flex: none;
    padding: 7px 10px;
    border: 0;
    background: transparent;
    border-radius: var(--radius-sm);
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
    line-height: 1.24;
    text-align: left;
  }

  nav button:hover {
    background: var(--field);
  }

  nav button[aria-current] {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--text);
  }

  .policy {
    position: relative;
    min-height: 0;
    overflow-y: auto;
    overflow-wrap: anywhere;
    padding: 2px 19px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--background);
    font-size: 13px;
    font-weight: 500;
    line-height: 1.54;
    user-select: text;
  }

  .policy :global(h1) {
    display: none;
  }

  .policy :global(h2) {
    margin: 20px 0 6px;
    font-size: 15px;
  }

  .policy :global(ul) {
    padding-inline-start: 20px;
  }

  .policy :global(li + li) {
    margin-top: 5px;
  }

  .policy :global(a) {
    color: var(--accent-fg);
  }

  .policy :global(table) {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }

  .policy :global(th:first-child) {
    width: 23%;
  }

  .policy :global(th:last-child) {
    width: 30%;
  }

  .policy :global(th),
  .policy :global(td) {
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  .actions {
    display: flex;
    grid-row: 4;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 10px;
  }

  .actions > .pill-button {
    height: 38px;
  }

  .actions > .pill-button:first-of-type {
    margin-inline-start: auto;
  }
</style>
