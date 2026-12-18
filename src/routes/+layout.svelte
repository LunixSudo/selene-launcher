<script lang="ts">
  import "@fontsource-variable/nunito";
  import "@fontsource-variable/pixelify-sans";
  import "#lib/styles/global.css";
  import "#lib/styles/motion.css";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, type Snippet } from "svelte";
  import { fade } from "svelte/transition";
  import { api } from "#lib/api.ts";
  import { coverOf, sceneOf } from "#lib/appearance.ts";
  import logo from "#lib/assets/logo.png";
  import Backdrop from "#lib/components/Backdrop.svelte";
  import BackdropPreview from "#lib/components/BackdropPreview.svelte";
  import CommandPalette from "#lib/components/CommandPalette.svelte";
  import DropOverlay from "#lib/components/DropOverlay.svelte";
  import NavDrawer from "#lib/components/NavDrawer.svelte";
  import PrivacyDialog from "#lib/components/PrivacyDialog.svelte";
  import TitleBar from "#lib/components/TitleBar.svelte";
  import Toaster from "#lib/components/Toaster.svelte";
  import WelcomeDialog from "#lib/components/WelcomeDialog.svelte";
  import { detectGpu } from "#lib/gpu.ts";
  import { trackNavigation } from "#lib/history.ts";
  import { locale, t } from "#lib/i18n/index.svelte.ts";
  import { preloadAccountViewer } from "#lib/navigation.ts";
  import { playClick } from "#lib/sound.ts";
  import { loadAccounts } from "#lib/state/accounts.svelte.ts";
  import { backdropPreview } from "#lib/state/backdrop-preview.svelte.ts";
  import { GameEvents } from "#lib/state/game-events.svelte.ts";
  import { discordPresence, library } from "#lib/state/instances.svelte.ts";
  import { Privacy } from "#lib/state/privacy.svelte.ts";
  import {
    applySettings,
    listenToWindowTheme,
    motionEnabled,
    settings,
  } from "#lib/state/settings.svelte.ts";
  import { ui } from "#lib/state/ui.svelte.ts";
  import { checkForUpdate } from "#lib/state/update.svelte.ts";
  import { afterNavigate, beforeNavigate } from "$app/navigation";
  import { page } from "$app/state";

  let { children }: { children: Snippet } = $props();
  const windowLabel = getCurrentWindow().label;
  const editorWindow = windowLabel.startsWith("editor-server-") || windowLabel === "file-editor";
  const serverScreen = $derived(page.route.id === "/servers" || page.route.id === "/server-editor");
  const stillBackdrop = $derived(!motionEnabled() || (serverScreen && !!detectGpu()?.weak));

  const privacy = new Privacy();
  onMount(() => {
    if (!editorWindow) void privacy.check();
  });

  const instance = $derived(
    page.route.id === "/instance/[id]"
      ? library.instances.find((entry) => entry.id === page.params.id)
      : undefined,
  );
  const own = $derived((instance && settings.instanceBackdrops[instance.id]) ?? "app");
  const backdrop = $derived(own === "app" ? settings.backdrop : own);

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
    if (import.meta.env.PROD && (event.key === "F5" || (ctrl && event.code === "KeyR"))) {
      event.preventDefault();
      return;
    }
    if (
      !privacy.accepted ||
      backdropPreview.kind ||
      event.defaultPrevented ||
      (event.target instanceof Element && event.target.closest(".cm-editor"))
    )
      return;
    if (ctrl && event.code === "KeyK") {
      event.preventDefault();
      ui.paletteOpen = !ui.paletteOpen;
    } else if (ctrl && event.code === "KeyF") {
      // Every page with a list marks its search field; Ctrl+F jumps there.
      const search = document.querySelector<HTMLInputElement>("[data-search]");
      event.preventDefault();
      search?.focus();
      search?.select();
    } else if (import.meta.env.PROD && ctrl && ["KeyP", "KeyU", "KeyG"].includes(event.code)) {
      event.preventDefault();
    }
  }

  beforeNavigate(({ to }) => {
    if (privacy.accepted && to?.route.id === "/skins") preloadAccountViewer();
  });
  afterNavigate(trackNavigation);

  const games = new GameEvents();
  $effect(() => {
    if (!privacy.accepted) return;
    void loadAccounts();
    void games.connect();
    return () => games.disconnect();
  });

  function onerror(event: Event) {
    if (event instanceof ErrorEvent) {
      void api.logUiError(`${event.message} at ${event.filename}:${event.lineno}`).catch(() => {});
    }
  }

  function onunhandledrejection(event: PromiseRejectionEvent) {
    const reason = event.reason;
    const text =
      reason instanceof Error ? (reason.stack ?? reason.message) : JSON.stringify(reason);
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

{#if editorWindow}
  <main class="editor-host">{@render children()}</main>
{:else if !privacy.accepted}
  <main class="startup" data-tauri-drag-region>
    {#if privacy.phase === "initial" || privacy.phase === "checking"}
      <img src={logo} alt="Selene" width="56" height="56">
    {:else}
      <PrivacyDialog {privacy} />
    {/if}
  </main>
{:else}
  <Backdrop
    kind={backdropPreview.kind ?? backdrop}
    still={stillBackdrop}
    cover={instance ? coverOf(instance.id, instance.cover) : null}
    scene={instance ? sceneOf(instance.id, instance.cover) : null}
  />
  {#if instance && own !== "cover"}
    {#key instance.id}
      <!-- The instance's cover across the top of its page, fading out under the tabs. -->
      <div
        class="wall"
        style:background={coverOf(instance.id, instance.cover)}
        aria-hidden="true"
        transition:fade={{ duration: motionEnabled() ? 260 : 0 }}
      ></div>
    {/key}
  {/if}
  <BackdropPreview />
  <div class="app" class:pinned={settings.menuPinned} class:previewing={backdropPreview.active}>
    <TitleBar />
    {#if games.failed}
      <div class="game-events-error" role="alert">
        {t("launch.eventsFailed")}
        <button type="button" class="pill-button" onclick={() => games.connect()}>
          {t("account.retry")}
        </button>
      </div>
    {/if}
    <main>
      {@render children()}
    </main>
  </div>
  <NavDrawer />
  <CommandPalette />
  <Toaster />
  <DropOverlay />
  {#if !settings.setupDone}
    <WelcomeDialog />
  {/if}
{/if}

<style>
  .startup {
    display: grid;
    height: 100dvh;
    place-items: center;
    background: var(--background);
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
  .wall {
    position: fixed;
    inset: var(--titlebar-height) 0 auto;
    z-index: 0;
    height: 184px;
    image-rendering: pixelated;
    mask-image: linear-gradient(transparent, #000 16%, #000 40%, transparent 92%);
    pointer-events: none;
  }

  .wall::after {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      var(--background),
      color-mix(in srgb, var(--background) 82%, transparent) 38%,
      color-mix(in srgb, var(--background) 44%, transparent)
    );
    content: "";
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
