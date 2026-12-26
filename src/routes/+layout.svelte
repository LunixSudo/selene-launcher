<script lang="ts">
  import "@fontsource-variable/nunito";
  import "@fontsource-variable/pixelify-sans";
  import "#lib/styles/global.css";
  import "#lib/styles/motion.css";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, type Snippet } from "svelte";
  import { api } from "#lib/api.ts";
  import { coverOf, sceneOf } from "#lib/appearance.ts";
  import logo from "#lib/assets/logo.png";
  import Backdrop from "#lib/components/Backdrop.svelte";
  import BackdropPreview from "#lib/components/BackdropPreview.svelte";
  import BrowserLinkDialog from "#lib/components/BrowserLinkDialog.svelte";
  import CommandPalette from "#lib/components/CommandPalette.svelte";
  import DropOverlay from "#lib/components/DropOverlay.svelte";
  import InstallPreviewDialog from "#lib/components/InstallPreviewDialog.svelte";
  import NavDrawer from "#lib/components/NavDrawer.svelte";
  import TitleBar from "#lib/components/TitleBar.svelte";
  import Toaster from "#lib/components/Toaster.svelte";
  import UpdateDialog from "#lib/components/UpdateDialog.svelte";
  import WelcomeDialog from "#lib/components/WelcomeDialog.svelte";
  import { errorLocation, rejectionSummary } from "#lib/diagnostics.ts";
  import { detectGpu } from "#lib/gpu.ts";
  import { trackNavigation } from "#lib/history.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { preloadAccountViewer } from "#lib/navigation.ts";
  import { changePage } from "#lib/page-motion.ts";
  import { shortcutCode } from "#lib/shortcut-code.ts";
  import { playClick, prepareClickSound } from "#lib/sound.ts";
  import { loadAccounts } from "#lib/state/accounts.svelte.ts";
  import { backdropPreview } from "#lib/state/backdrop-preview.svelte.ts";
  import { catalogs } from "#lib/state/catalog-sessions.svelte.ts";
  import { loadCatalogs } from "#lib/state/catalogs.svelte.ts";
  import { GameEvents } from "#lib/state/game-events.svelte.ts";
  import { discordPresence, library } from "#lib/state/instances.svelte.ts";
  import { Privacy } from "#lib/state/privacy.svelte.ts";
  import {
    applySettings,
    instanceBackdrop,
    listenToWindowTheme,
    motionEnabled,
    settings,
  } from "#lib/state/settings.svelte.ts";
  import { ui } from "#lib/state/ui.svelte.ts";
  import { checkForUpdate } from "#lib/state/update.svelte.ts";
  import { afterNavigate, beforeNavigate, onNavigate } from "$app/navigation";
  import { page } from "$app/state";

  let { children }: { children: Snippet } = $props();
  let content = $state<HTMLElement>();
  const windowLabel = getCurrentWindow().label;
  const editorWindow = windowLabel.startsWith("editor-server-") || windowLabel === "file-editor";
  const serverScreen = $derived(page.route.id === "/servers" || page.route.id === "/server-editor");
  const stillBackdrop = $derived(!motionEnabled() || (serverScreen && !!detectGpu()?.weak));

  const privacy = new Privacy();
  onMount(() => {
    if (editorWindow) return;
    void loadCatalogs();
    void privacy.check();
  });

  const instance = $derived(
    page.route.id === "/instance/[id]" && page.params.id
      ? library.byId.get(page.params.id)
      : undefined,
  );
  const own = $derived(instance ? instanceBackdrop(instance.id) : "app");
  const backdrop = $derived(own === "app" ? settings.backdrop : own);
  const wallpaper = $derived(backdrop !== "none" && backdrop !== "cover");
  const scene = $derived(instance ? sceneOf(instance.id, instance.cover) : null);

  $effect(() => {
    document.documentElement.lang = locale();
  });

  $effect(() => {
    applySettings(editorWindow);
  });

  // Draw with the native theme before showing the main window.
  onMount(() => {
    let active = true;
    const subscription = listenToWindowTheme();
    void subscription.then(() => {
      if (editorWindow || !active) return;
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (active) void getCurrentWindow().show();
        }),
      );
    });
    return () => {
      active = false;
      void subscription.then((unlisten) => unlisten?.());
    };
  });

  // Endless animations stop while the window is in the background, so they cost the game
  // nothing while it is played.
  $effect(() => {
    const root = document.documentElement;
    const update = () => {
      root.dataset.window = document.hasFocus() ? "active" : "background";
    };
    update();
    addEventListener("focus", update);
    addEventListener("blur", update);
    return () => {
      removeEventListener("focus", update);
      removeEventListener("blur", update);
    };
  });

  let sentPresence = "";
  $effect(() => {
    if (!privacy.accepted) return;
    const presence = settings.discordStatus ? discordPresence() : null;
    const key = JSON.stringify(presence);
    if (key !== sentPresence) {
      sentPresence = key;
      api.setDiscordPresence(presence).catch(() => {});
    }
  });

  $effect(() => {
    if (privacy.accepted && import.meta.env.PROD && settings.checkUpdates) {
      void checkForUpdate();
    }
  });

  // The webview's own menu (open link in new window, save link as) makes no sense here.
  function oncontextmenu(event: MouseEvent) {
    if (!(event.target as HTMLElement).closest("input, textarea, .cm-content")) {
      event.preventDefault();
    }
  }

  $effect(() => (settings.clickSound ? prepareClickSound() : undefined));

  const CLICKABLE =
    "button:enabled, a[href], [role='tab'], input[type='checkbox'], label:has(input[type='radio'])";

  function onpointerdown(event: PointerEvent) {
    if (
      settings.clickSound &&
      event.button === 0 &&
      (event.target as HTMLElement).closest(CLICKABLE)
    ) {
      playClick();
    }
  }

  // Ctrl, Shift or middle click on a link would open a bare webview window.
  function blockNewWindow(event: MouseEvent) {
    const opensWindow = event.button === 1 || event.ctrlKey || event.shiftKey || event.metaKey;
    if (opensWindow && (event.target as HTMLElement).closest("a")) {
      event.preventDefault();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    const ctrl = event.ctrlKey || event.metaKey;
    const code = ctrl ? shortcutCode(event) : event.code;
    if (import.meta.env.PROD && (event.key === "F5" || (ctrl && code === "KeyR"))) {
      event.preventDefault();
      return;
    }
    if (
      !privacy.accepted ||
      backdropPreview.kind ||
      event.defaultPrevented ||
      event.isComposing ||
      (event.target instanceof Element && event.target.closest(".cm-editor"))
    )
      return;
    if (!ctrl) return;
    const modal = event.target instanceof Element ? event.target.closest("dialog[open]") : null;
    if (code === "KeyK") {
      event.preventDefault();
      if (!modal || ui.paletteOpen) ui.paletteOpen = !ui.paletteOpen;
    } else if (code === "KeyF") {
      event.preventDefault();
      const scope = modal ?? document;
      const search = scope.querySelector<HTMLInputElement>(
        "[data-search]:not(:disabled, [hidden] *, dialog:not([open]) *)",
      );
      if (!search) return;
      search.focus({ preventScroll: true });
      search.select();
      search.scrollIntoView({ block: "nearest", inline: "nearest" });
    } else if (import.meta.env.PROD && ["KeyP", "KeyU", "KeyG"].includes(code)) {
      event.preventDefault();
    }
  }

  beforeNavigate(({ to }) => {
    if (privacy.accepted && to?.route.id === "/skins") preloadAccountViewer();
  });
  onNavigate((navigation) => changePage(content, navigation));
  afterNavigate(trackNavigation);

  const games = new GameEvents();
  $effect(() => {
    if (!privacy.accepted) return;
    void loadAccounts();
    void catalogs.start(games.connect());
    return () => games.disconnect();
  });

  function onerror(event: Event) {
    if (event instanceof ErrorEvent) {
      const location = errorLocation(event.filename, event.lineno, event.colno);
      void api.logUiError(`${event.message} at ${location}`).catch(() => {});
    }
  }

  function onunhandledrejection(event: PromiseRejectionEvent) {
    const text = rejectionSummary(event.reason);
    void api.logUiError(`unhandled: ${text}`).catch(() => {});
  }
</script>

<svelte:window
  {oncontextmenu}
  {onkeydown}
  {onpointerdown}
  onclick={blockNewWindow}
  onauxclick={blockNewWindow}
  {onerror}
  {onunhandledrejection}
/>

{#snippet startupLogo()}
  <img src={logo} alt="Selene" width="56" height="56">
{/snippet}

{#if editorWindow}
  <main class="editor-host">{@render children()}</main>
{:else if !privacy.accepted}
  <main class="startup" data-tauri-drag-region>
    {#if privacy.phase === "initial" || privacy.phase === "checking"}
      {@render startupLogo()}
    {:else}
      {#await import("#lib/components/PrivacyDialog.svelte")}
        {@render startupLogo()}
      {:then { default: PrivacyDialog }}
        <PrivacyDialog {privacy} />
      {:catch}
        <section class="policy-error">
          <h1>{t("privacy.title")}</h1>
          <p role="alert">{t("privacy.loadFailed")}</p>
          <button type="button" class="pill-button" onclick={() => getCurrentWindow().close()}>
            {t("window.close")}
          </button>
          <button
            type="button"
            class="pill-button primary"
            onclick={() => window.location.reload()}
          >
            {t("account.retry")}
          </button>
        </section>
      {/await}
    {/if}
  </main>
{:else}
  <Backdrop
    kind={backdropPreview.kind ?? backdrop}
    still={stillBackdrop}
    cover={instance ? coverOf(instance.id, instance.cover) : null}
    {scene}
  />
  <BackdropPreview />
  <div
    class={[
      "app",
      {
        pinned: settings.menuPinned,
        previewing: backdropPreview.active,
        wallpaper,
        shade: (wallpaper && serverScreen) || (!!instance && (backdrop !== "cover" || !scene)),
      },
    ]}
  >
    <TitleBar />
    <UpdateDialog />
    {#if games.failed}
      <div class="game-events-error" role="alert">
        {t("launch.eventsFailed")}
        <button type="button" class="pill-button" onclick={() => games.connect()}>
          {t("account.retry")}
        </button>
      </div>
    {/if}
    <main bind:this={content}>
      {@render children()}
    </main>
  </div>
  <NavDrawer />
  <CommandPalette />
  <Toaster />
  {#if catalogs.decision}
    <InstallPreviewDialog queue={catalogs.decision.queue} name={catalogs.decision.name} />
  {/if}
  <DropOverlay />
  {#if !settings.setupDone}
    <WelcomeDialog />
  {/if}
{/if}
{#if !editorWindow}
  <BrowserLinkDialog />
{/if}

<style>
  .startup {
    display: grid;
    height: 100dvh;
    place-items: center;
    background: var(--background);
  }

  .policy-error {
    max-width: 430px;
    padding: 28px;
    text-align: center;
  }

  .policy-error h1 {
    font-size: 22px;
  }

  .policy-error p {
    margin: 8px 0 20px;
    color: var(--text-2);
  }

  .policy-error button + button {
    margin-inline-start: 8px;
  }

  .game-events-error {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 6px 16px;
    font-size: 14px;
    color: var(--danger-text);
    background: var(--surface-strong);
  }

  .editor-host {
    height: 100dvh;
    padding: 0;
    overflow: hidden;
    background: var(--surface-solid);
  }

  .app.wallpaper {
    background: linear-gradient(
      color-mix(in srgb, var(--background) 60%, transparent) 92px,
      transparent 258px
    );
  }

  .app.shade {
    background: linear-gradient(
      color-mix(in srgb, var(--background) 72%, transparent) 180px,
      transparent 380px
    );
  }

  .app.previewing,
  .app.previewing ~ :global(.drawer),
  .app.previewing ~ :global(.handle) {
    opacity: 0;
  }

  .app {
    transition: opacity 180ms var(--ease);
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    height: 100vh;
    /* Only the page's scroll area should move when a focused control comes into view. */
    overflow: clip;
  }

  main {
    flex: 1;
    min-height: 0;
    padding: 4px 32px 24px 40px;
  }

  .pinned main {
    padding-left: calc(var(--drawer-width) + 32px);
  }

  @media (width <= 960px) {
    main {
      padding-right: 22px;
      padding-left: 32px;
    }
  }
</style>
