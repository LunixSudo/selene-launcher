<script lang="ts">
  import { tick } from "svelte";
  import MoonPhase from "#lib/components/MoonPhase.svelte";
  import PlayerHead from "#lib/components/PlayerHead.svelte";
  import PlayerNameDialog from "#lib/components/PlayerNameDialog.svelte";
  import SignInProblem from "#lib/components/SignInProblem.svelte";
  import { openExternal } from "#lib/external-links.svelte.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { focusMenuItem, navigateMenu } from "#lib/menu.ts";
  import { preloadAccountViewer } from "#lib/navigation.ts";
  import { popup } from "#lib/popup.ts";
  import {
    activeAccount,
    cancelSignIn,
    loadAccounts,
    session,
    signIn,
    signOut,
    switchAccount,
  } from "#lib/state/accounts.svelte.ts";

  let open = $state<"accounts" | "waiting" | null>(null);
  let root: HTMLDivElement;

  const active = $derived(activeAccount());
  const expired = $derived(Boolean(active && session.expired.includes(active.id)));
  const retry = $derived(session.loadFailed && !session.signingIn);

  let button: HTMLButtonElement;
  let menu = $state<HTMLDivElement>();
  const hasMenu = $derived(
    !retry &&
      (session.signingIn ||
        (session.accounts.length > 0 && (!expired || session.accounts.length > 1))),
  );

  $effect(() => {
    if (!open) return;
    if (!hasMenu || (open === "waiting" && !session.signingIn)) {
      dismiss();
      return;
    }
    const closeOutside = (event: Event) => {
      if (!(event.target instanceof Node) || !root.contains(event.target)) open = null;
    };
    window.addEventListener("pointerdown", closeOutside);
    window.addEventListener("focusin", closeOutside);
    return () => {
      window.removeEventListener("pointerdown", closeOutside);
      window.removeEventListener("focusin", closeOutside);
    };
  });

  async function show(key: "Home" | "End" = "Home") {
    open = session.signingIn ? "waiting" : "accounts";
    await tick();
    if (open && menu) focusMenuItem(menu, key);
  }

  function dismiss() {
    open = null;
    button.focus({ preventScroll: true });
  }

  function toggle() {
    if (open) dismiss();
    else if (retry) void loadAccounts();
    else if (hasMenu) void show();
    else void signIn();
  }

  function onkeydown(event: KeyboardEvent) {
    if (!hasMenu || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
    event.preventDefault();
    void show(event.key === "ArrowDown" ? "Home" : "End");
  }

  function choose(id: string) {
    dismiss();
    void switchAccount(id);
  }

  function act(action: () => unknown) {
    dismiss();
    void action();
  }
</script>

{#snippet icon(path: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={path} /></svg>
{/snippet}

<div class="account" bind:this={root}>
  <button
    type="button"
    bind:this={button}
    {onkeydown}
    class={["pill", { expired: retry || (expired && !session.signingIn) }]}
    disabled={session.changing || (session.loading && !session.signingIn)}
    title={retry ? t("account.loadFailed") : undefined}
    aria-haspopup={hasMenu ? "menu" : undefined}
    aria-expanded={hasMenu ? !!open : undefined}
    onclick={toggle}
  >
    {#if session.signingIn}
      <span class="moon"><MoonPhase percent={50} /></span>
      <span>{t("account.waitingShort")}</span>
    {:else if retry}
      <span class="plus">{@render icon("M20 5v6h-6M20 11a8 8 0 1 0-2 6")}</span>
      <span class="sr-only">{t("account.loadFailed")}</span>
      <span>{t("account.retry")}</span>
    {:else if session.loading && !active}
      <span class="moon"><MoonPhase percent={50} /></span>
      <span>{t("account.menu")}</span>
    {:else if active}
      <PlayerHead skin={active.skin} name={active.name} size={24} />
      <span>{expired ? t("account.signInAgain") : active.name}</span>
    {:else}
      <span class="plus">{@render icon("M12 6v12M6 12h12")}</span>
      <span>{t("account.signIn")}</span>
    {/if}
  </button>

  {#if open && hasMenu}
    <div
      class="menu"
      bind:this={menu}
      transition:popup
      role="menu"
      aria-label={t("account.menu")}
      tabindex="-1"
      onkeydown={(event) => navigateMenu(event, dismiss)}
    >
      {#each session.accounts as account (account.id)}
        {const current = $derived(account.id === session.active)}
        {const lapsed = $derived(session.expired.includes(account.id))}
        <div class="who">
          <button
            type="button"
            role="menuitemradio"
            aria-checked={current}
            disabled={session.changing || session.signingIn}
            class="pick"
            onclick={() => choose(account.id)}
          >
            <PlayerHead skin={account.skin} name={account.name} size={36} />
            <span class="names">
              <span class="name">{account.name}</span>
              <span class={["sub", { bad: lapsed }]}>
                {lapsed
                  ? t("account.expired")
                  : current
                    ? t("account.current")
                    : t("account.switchTo")}
              </span>
            </span>
            {#if current && !lapsed}
              <span class="check">{@render icon("M6 12.5l4 4 8-9")}</span>
            {/if}
          </button>
          {#if lapsed && !session.signingIn}
            <button
              type="button"
              role="menuitem"
              class="pill-button again"
              onclick={() => act(signIn)}
            >
              {t("account.signInAgain")}
            </button>
          {/if}
        </div>
      {/each}

      {#if session.signingIn}
        <div class="waiting reveal">
          <span class="moon"><MoonPhase percent={50} /></span>
          <span>{t("account.waiting")}</span>
          <button type="button" role="menuitem" class="cancel" onclick={() => act(cancelSignIn)}>
            {t("account.cancel")}
          </button>
        </div>
      {/if}

      <hr>
      <button
        type="button"
        role="menuitem"
        class="item"
        disabled={session.signingIn || session.changing}
        onclick={() => act(signIn)}
      >
        {@render icon("M12 5v14M5 12h14")}
        {t("account.add")}
      </button>
      {#if active}
        <button
          type="button"
          role="menuitem"
          class="item"
          disabled={session.signingIn || session.changing}
          onclick={() => act(() => (session.naming = "change"))}
        >
          {@render icon("M15.5 4.5l4 4L9 19H5v-4z")}
          {t("playerName.changeTitle")}
        </button>
        <a
          class="item"
          role="menuitem"
          href="/skins"
          onpointerenter={preloadAccountViewer}
          onfocus={preloadAccountViewer}
          onclick={() => (open = null)}
        >
          {@render icon("M9 3.5 4 6l2 4 2-1v11h8V9l2 1 2-4-5-2.5a3 3 0 0 1-6 0z")}
          {t("account.skin")}
        </a>
      {/if}
      <button
        type="button"
        role="menuitem"
        class="item"
        onclick={() => act(() => openExternal("https://account.microsoft.com/"))}
      >
        {@render icon("M14 5h5v5M19 5l-8 8M17 13.5V19H5V7h5.5")}
        {t("account.microsoft")}
      </button>
      {#if active}
        <hr>
        <button
          type="button"
          role="menuitem"
          class="item danger"
          disabled={session.signingIn || session.changing}
          onclick={() => act(() => signOut(active.id))}
        >
          {@render icon("M14 4.5h4.5v15H14M10 8l-4 4 4 4M6 12h9")}
          {t("account.signOutOf", { name: active.name })}
        </button>
      {/if}
    </div>
  {/if}

  <PlayerNameDialog />

  {#if session.error && !open}
    <div class="problem" transition:popup>
      <SignInProblem error={session.error} ondismiss={() => (session.error = null)} />
    </div>
  {/if}
</div>

<style>
  :global(:root[data-motion="on"]) .pill > span {
    transition: opacity 170ms ease-out;

    @starting-style {
      opacity: 0;
    }
  }

  .account {
    position: relative;
    display: flex;
    align-items: center;
    margin-right: 8px;
  }

  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 14px 0 4px;
    border: none;
    border-radius: 999px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text);
    font-size: 13px;
    font-weight: 800;
    transition:
      background 150ms var(--ease),
      box-shadow 150ms var(--ease);
  }

  .pill:hover,
  .pill[aria-expanded="true"] {
    background: var(--surface-hover);
  }

  .pill :global(.head) {
    border-radius: 8px;
  }

  .pill.expired {
    box-shadow:
      inset 0 0 0 1.5px var(--danger-text),
      0 0 14px -4px color-mix(in srgb, var(--danger-text) 60%, transparent);
  }

  .plus {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
  }

  .plus svg {
    width: 14px;
    height: 14px;
    stroke-width: 2.4;
  }

  .moon {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    color: var(--gold);
    animation: pulse 1.6s ease-in-out infinite var(--loop-state);
  }

  @keyframes pulse {
    50% {
      opacity: 0.45;
    }
  }

  .menu,
  .problem {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    z-index: 31;
    width: 340px;
    max-height: calc(100dvh - var(--titlebar-height) - 16px);
    overflow-y: auto;
    overscroll-behavior: contain;
    border-radius: var(--radius-lg);
    background: var(--surface-strong);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border),
      0 30px 60px -20px rgb(0 0 0 / 0.6);
    backdrop-filter: var(--glass);
  }

  .menu {
    display: grid;
    grid-auto-rows: max-content;
    gap: 2px;
    padding: 8px;
  }

  .problem {
    width: 380px;
    padding: 16px 14px 16px 16px;
  }

  .who {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pick {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 8px;
    border: none;
    border-radius: 14px;
    background: transparent;
    color: var(--text);
    text-align: left;
  }

  .pick,
  .item {
    transition:
      background-color 140ms var(--ease),
      color 140ms var(--ease);
  }

  .pick:focus-visible,
  .pick:hover {
    background: var(--field);
  }

  .pick :global(.head) {
    border-radius: 10px;
  }

  .names {
    display: grid;
    flex: 1;
    gap: 1px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    font-size: 15px;
    font-weight: 800;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    color: var(--text-muted);
    font-size: 12.5px;
    font-weight: 650;
  }

  .sub.bad {
    color: var(--danger-text);
  }

  .check {
    display: flex;
    color: var(--accent-fg);
  }

  .check svg {
    stroke-width: 2.2;
  }

  .again {
    margin-right: 6px;
  }

  .waiting {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
  }

  .cancel {
    margin-left: auto;
    padding: 4px 8px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--accent-fg);
    font-size: 13px;
    font-weight: 800;
  }

  hr {
    width: calc(100% - 16px);
    height: 1px;
    margin: 6px auto;
    border: none;
    background: var(--border);
  }

  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 12px;
    border: none;
    border-radius: 12px;
    background: transparent;
    color: var(--text);
    font-size: 14px;
    font-weight: 750;
    text-align: left;
    text-decoration: none;
  }

  .item svg {
    color: var(--text-2);
  }

  .item:disabled {
    opacity: 0.5;
  }

  .item:focus-visible,
  .item:hover:enabled,
  a.item:hover {
    background: var(--field);
  }

  .item.danger,
  .item.danger svg {
    color: var(--danger-text);
  }
</style>
