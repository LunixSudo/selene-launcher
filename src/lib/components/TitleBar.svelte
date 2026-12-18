<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import logo from "#lib/assets/logo.png";
  import AccountMenu from "#lib/components/AccountMenu.svelte";
  import Downloads from "#lib/components/Downloads.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { ui } from "#lib/state/ui.svelte.ts";
  import { installUpdate, launcherUpdate } from "#lib/state/update.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { listenForClose, minimize } from "#lib/window-motion.ts";

  const appWindow = getCurrentWindow();
  onMount(() => listenForClose(appWindow));
</script>

<header class="titlebar" data-tauri-drag-region>
  <a class="brand" href="/">
    <img class="logo" src={logo} alt="" width="24" height="24">
    <span class="wordmark">Selene</span>
  </a>

  <div class="controls">
    <button type="button" class="search" onclick={() => (ui.paletteOpen = true)}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20" />
      </svg>
      <span class="search-label">{t("palette.title")}</span>
      <kbd>Ctrl K</kbd>
    </button>
    {#if launcherUpdate.available}
      <button
        type="button"
        class="update"
        disabled={launcherUpdate.installing}
        {@attach tooltip(launcherUpdate.error ?? launcherUpdate.available.notes)}
        onclick={installUpdate}
      >
        {launcherUpdate.installing
          ? t("update.installing")
          : t("update.available", { version: launcherUpdate.available.version })}
      </button>
    {/if}
    <a class="settings" href="/friends#invitations" {@attach tooltip(t("social.invitations"))}>
      <span class="label">{t("social.invitations")}</span>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2H5zM10 20.5h4" />
      </svg>
    </a>
    <Downloads />
    <AccountMenu />
    <a class="settings" href="/settings" {@attach tooltip(t("settings.title"))}>
      <span class="label">{t("settings.title")}</span>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
        <circle cx="15" cy="7" r="2" />
        <circle cx="9" cy="17" r="2" />
      </svg>
    </a>
    <button type="button" aria-label={t("window.minimize")} onclick={() => minimize(appWindow)}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1 5h8" /></svg>
    </button>
    <button
      type="button"
      aria-label={t("window.maximize")}
      onclick={() => appWindow.toggleMaximize()}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <rect x="1.5" y="1.5" width="7" height="7" rx="1" />
      </svg>
    </button>
    <button
      type="button"
      class="close"
      aria-label={t("window.close")}
      onclick={() => appWindow.close()}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" /></svg>
    </button>
  </div>
</header>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--titlebar-height);
    padding-left: 18px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    color: inherit;
    text-decoration: none;
  }

  .logo {
    width: 24px;
    height: 24px;
    filter: drop-shadow(0 2px 6px rgb(109 59 222 / 0.45));
  }

  .wordmark {
    font-family: var(--font-display);
    font-size: 16px;
    font-weight: var(--display-weight);
  }

  .controls > .search {
    display: flex;
    gap: 10px;
    width: 250px;
    height: 32px;
    margin-right: 8px;
    padding: 0 6px 0 12px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text-muted);
    font-size: 13.5px;
    font-weight: 650;
    backdrop-filter: var(--glass);
  }

  .controls > .search:hover {
    background: var(--surface-hover);
    color: var(--text-2);
  }

  .search-label {
    flex: 1;
    text-align: left;
  }

  kbd {
    padding: 2px 7px;
    border-radius: 6px;
    background: var(--field);
    box-shadow: 0 0 0 1px var(--border);
    color: var(--text-2);
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 750;
  }

  .update {
    width: auto;
    height: 26px;
    margin-right: 6px;
    padding: 0 12px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 12px;
    font-weight: 600;
  }

  .controls {
    display: flex;
    align-items: center;
    height: 100%;
  }

  .controls > button,
  .settings {
    display: grid;
    place-items: center;
    width: 46px;
    height: 100%;
    border: none;
    background: transparent;
    transition: background 120ms var(--ease);
  }

  .controls > button:hover {
    background: var(--surface-hover);
  }

  .settings {
    width: 32px;
    height: 32px;
    margin: 0 6px 0 4px;
    border-radius: 999px;
    color: inherit;
  }

  .settings:hover {
    background: var(--surface-hover);
  }

  .settings .label {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .controls .close:hover {
    background: var(--danger);
    color: #ffffff;
  }

  .controls svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }

  .settings svg {
    width: 16px;
    height: 16px;
    stroke-width: 1.6;
    stroke-linecap: round;
  }

  .controls > .search svg {
    flex: none;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
</style>
