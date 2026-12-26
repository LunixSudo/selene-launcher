<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import logo from "#lib/assets/logo.png";
  import AccountMenu from "#lib/components/AccountMenu.svelte";
  import Downloads from "#lib/components/Downloads.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { catalogs } from "#lib/state/catalog-sessions.svelte.ts";
  import { saveBeforeExit } from "#lib/state/exit.ts";
  import { toast } from "#lib/state/toasts.svelte.ts";
  import { ui } from "#lib/state/ui.svelte.ts";
  import { launcherUpdate, updateLabel } from "#lib/state/update.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { listenForClose, minimize } from "#lib/window-motion.ts";

  const appWindow = getCurrentWindow();
  let maximized = $state(false);

  let background = $state(false);

  async function canClose() {
    const issue = await saveBeforeExit();
    if (issue) {
      toast({ kind: "error", ...issue });
      return false;
    }
    try {
      await catalogs.flush();
      if (!catalogs.progressing) return true;
      await invoke("background_catalog", { finished: false });
      background = true;
    } catch {
      toast({ kind: "error", title: t("downloads.title"), body: t("catalog.saveFailed") });
    }
    return false;
  }

  $effect(() => {
    if (background && !catalogs.progressing) void finishBackground();
  });

  async function finishBackground() {
    try {
      await catalogs.flush();
      if (!background || catalogs.progressing) return;
      background = false;
      await invoke("background_catalog", { finished: true });
    } catch {
      background = false;
      await appWindow.show();
      toast({ kind: "error", title: t("downloads.title"), body: t("catalog.saveFailed") });
    }
  }

  onMount(() => {
    const off = listenForClose(appWindow, canClose);
    let timer: ReturnType<typeof setTimeout>;
    let revision = 0;
    async function readSize() {
      const current = ++revision;
      const value = await appWindow.isMaximized().catch(() => undefined);
      if (value !== undefined && current === revision) maximized = value;
    }
    function onResize() {
      clearTimeout(timer);
      timer = setTimeout(readSize, 80);
    }
    void readSize();
    window.addEventListener("resize", onResize);
    return () => {
      revision++;
      clearTimeout(timer);
      window.removeEventListener("resize", onResize);
      off();
    };
  });
</script>

<header class="titlebar" data-tauri-drag-region>
  <a class="brand" href="/">
    <img class="logo" src={logo} alt="" width="24" height="24">
    <span class="wordmark">Selene</span>
  </a>

  <div class="controls">
    <button
      type="button"
      class="commands"
      aria-label={t("palette.title")}
      {@attach tooltip(t("palette.title"))}
      aria-haspopup="dialog"
      aria-keyshortcuts="Control+K"
      onclick={() => (ui.paletteOpen = true)}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d={UI_ICONS.search} />
      </svg>
      <span>{t("palette.commands")}</span>
      <kbd>Ctrl K</kbd>
    </button>
    {#if launcherUpdate.available}
      <button
        type="button"
        class="update"
        disabled={launcherUpdate.installing || launcherUpdate.checking}
        aria-label={updateLabel(launcherUpdate.available)}
        {@attach tooltip(launcherUpdate.error ?? updateLabel(launcherUpdate.available))}
        aria-haspopup="dialog"
        onclick={() => (launcherUpdate.open = true)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d={launcherUpdate.available.portable ? UI_ICONS.shortcut : UI_ICONS.backup} />
        </svg>
        <span>{launcherUpdate.available.version}</span>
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
    <button
      type="button"
      class="caption"
      aria-label={t("window.minimize")}
      onclick={() => minimize(appWindow)}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1 5h8" /></svg>
    </button>
    <button
      type="button"
      class="caption"
      aria-label={t(maximized ? "window.restore" : "window.maximize")}
      onclick={() => appWindow.toggleMaximize()}
    >
      {#if maximized}
        <svg class="restore" viewBox="0 0 24 24" aria-hidden="true">
          <path d={UI_ICONS.copy} />
        </svg>
      {:else}
        <svg viewBox="0 0 10 10" aria-hidden="true">
          <rect x="1" y="1" width="8" height="8" rx="1" />
        </svg>
      {/if}
    </button>
    <button
      type="button"
      class="caption close"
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

  .commands,
  .update {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    margin-right: 6px;
    padding: 0 7px 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 680;
    white-space: nowrap;
  }

  .commands:hover {
    background: var(--surface-hover);
    color: var(--text);
  }

  kbd {
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--field);
    box-shadow: 0 0 0 1px var(--border);
    font: inherit;
    font-size: 11px;
  }

  .update {
    padding-right: 10px;
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 750;
  }

  .update:enabled:hover {
    background: var(--accent-hover);
  }

  .update span {
    max-width: 13ch;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (max-width: 1000px) {
    .commands:has(+ .update) kbd {
      display: none;
    }
  }

  .controls {
    display: flex;
    align-items: center;
    height: 100%;
  }

  .caption,
  .settings {
    display: grid;
    place-items: center;
    width: 46px;
    height: 100%;
    border: none;
    background: transparent;
    transition: background 120ms var(--ease);
  }

  .caption:hover {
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

  .caption svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }

  .caption .restore {
    width: 14px;
    height: 14px;
    stroke-width: 1.8;
  }

  .settings svg,
  .commands svg,
  .update svg {
    flex: none;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
