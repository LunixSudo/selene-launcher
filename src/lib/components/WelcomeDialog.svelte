<script lang="ts">
  import { open as openFile } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { api, type VersionSummary } from "#lib/api.ts";
  import { COVERS } from "#lib/appearance.ts";
  import LocaleSelect from "#lib/components/LocaleSelect.svelte";
  import MoonPhase from "#lib/components/MoonPhase.svelte";
  import PlayerHead from "#lib/components/PlayerHead.svelte";
  import Select from "#lib/components/Select.svelte";
  import SignInProblem from "#lib/components/SignInProblem.svelte";
  import { openModal } from "#lib/dialog.ts";
  import { describeError } from "#lib/errors.ts";
  import { detectGpu } from "#lib/gpu.ts";
  import { instanceHref } from "#lib/history.ts";
  import { type MessageKey, t } from "#lib/i18n/index.svelte.ts";
  import { type CommonLoader, LOADER_NAMES } from "#lib/loaders.ts";
  import {
    activeAccount,
    cancelSignIn,
    loadAccounts,
    session,
    signIn,
  } from "#lib/state/accounts.svelte.ts";
  import { createInstance, library } from "#lib/state/instances.svelte.ts";
  import { BEAUTIFUL, FAST, matchesLook, settings } from "#lib/state/settings.svelte.ts";
  import { SetupLoaders } from "#lib/state/setup-loaders.svelte.ts";
  import { goto } from "$app/navigation";

  type Step = "look" | "account" | "pack";
  type Pick = "vanilla" | "fps" | "pack" | "file";

  const STEPS: Step[] = ["look", "account", "pack"];
  /** Show the most popular versions alongside the latest release. */
  const POPULAR = ["1.21.1", "1.20.1", "1.16.5", "1.12.2"];
  const VERSION_HINTS: Record<string, "hint121" | "hint120" | "hint116" | "hint112"> = {
    "1.21.1": "hint121",
    "1.20.1": "hint120",
    "1.16.5": "hint116",
    "1.12.2": "hint112",
  };
  /** Few mods are available for releases this new. */
  const FRESH_DAYS = 60;
  /** Modrinth performance mods by loader. Skip missing projects. */
  const FPS_MODS: Record<CommonLoader, string[]> = {
    fabric: ["sodium", "lithium", "iris", "ferrite-core"],
    quilt: ["sodium", "lithium", "iris", "ferrite-core"],
    neoforge: ["sodium", "lithium", "iris", "ferrite-core"],
    forge: ["embeddium", "oculus", "ferrite-core", "modernfix"],
  };
  const PICKS: { value: Pick; cover: string | null }[] = [
    { value: "vanilla", cover: "plains" },
    { value: "fps", cover: "snowfall" },
    { value: "pack", cover: "dusk" },
    { value: "file", cover: null },
  ];

  const PICK_TEXT = {
    vanilla: { title: "welcome.vanilla", hint: "welcome.vanillaHint" },
    fps: { title: "welcome.fps", hint: "welcome.fpsHint" },
    pack: { title: "welcome.modpack", hint: "welcome.modpackHint" },
    file: { title: "welcome.file", hint: "welcome.fileHint" },
  } as const satisfies Record<Pick, { title: MessageKey; hint: MessageKey }>;

  const titleId = $props.id();
  const gpu = detectGpu();

  let dialog: HTMLDialogElement;
  let step = $state<Step>("look");
  let pick = $state<Pick>("vanilla");
  let versions = $state.raw<VersionSummary[] | null>(null);
  let languageFailed = $state(false);
  let versionError = $state<string | null>(null);
  let version = $state("");
  const loaders = new SetupLoaders();
  let error = $state<string | null>(null);
  let working = $state(false);

  const beautiful = $derived(matchesLook(BEAUTIFUL));
  const account = $derived(activeAccount());
  const releases = $derived((versions ?? []).filter((entry) => entry.kind === "release"));
  const latest = $derived(releases[0]);
  const chips = $derived(
    latest
      ? [
          latest.id,
          ...POPULAR.filter((id) => id !== latest.id && releases.some((r) => r.id === id)),
        ]
      : [],
  );
  const other = $derived(Boolean(version) && !chips.includes(version));
  const availableLoaders = $derived(releases.find(({ id }) => id === version)?.availableLoaders);
  const versionHint = $derived.by(() => {
    if (version === latest?.id) {
      const days = (Date.now() - new Date(latest.releaseTime).getTime()) / 86_400_000;
      return days < FRESH_DAYS ? t("welcome.versionFresh") : "";
    }
    const hint = VERSION_HINTS[version];
    return hint ? t(`welcome.${hint}`) : "";
  });
  const loader = $derived(loaders.selected);
  const loaderHint = $derived(
    loader === "forge"
      ? t("welcome.loaderForge")
      : loader === "quilt"
        ? t("welcome.loaderQuilt")
        : t("welcome.loaderSodium"),
  );
  const needsVersion = $derived(pick === "vanilla" || pick === "fps");
  const ready = $derived(
    !working &&
      (!needsVersion || (Boolean(version) && (pick === "vanilla" || loaders.target !== null))),
  );

  onMount(() => {
    const modal = dialog;
    openModal(modal);
    Object.assign(settings, gpu && !gpu.weak ? BEAUTIFUL : FAST);
    return () => modal.close();
  });

  // Sign-in can replace the focused button without changing the current step.
  function focusAction(button: HTMLButtonElement) {
    button.focus({ preventScroll: true });
  }

  function showPacks() {
    step = "pack";
    void loadVersions();
  }

  async function loadVersions() {
    versionError = null;
    try {
      versions = await api.versions();
      chooseVersion(latest?.id ?? "");
      if (!version) versionError = t("modpacks.noVersions");
    } catch (err) {
      versionError = describeError(err);
    }
  }

  function chooseVersion(next: string) {
    version = next;
    error = null;
    if (pick === "fps") loaders.load(version, availableLoaders);
  }

  function choosePack(next: Pick) {
    pick = next;
    error = null;
    if (pick === "fps") loaders.load(version, availableLoaders);
  }

  function retryOptions() {
    // The retry button disappears while the request runs.
    dialog.querySelector<HTMLButtonElement>('.pick[aria-pressed="true"]')?.focus();
    if (versionError) void loadVersions();
    else loaders.retry();
  }

  function chooseLook(pretty: boolean) {
    Object.assign(settings, pretty ? BEAUTIFUL : FAST);
  }

  function finish() {
    settings.setupDone = true;
  }

  async function start() {
    if (!ready) return;
    working = true;
    error = null;
    try {
      if (pick === "pack") {
        finish();
        await goto("/modpacks");
      } else if (pick === "file") {
        const path = await openFile({
          filters: [{ name: t("instances.packFiles"), extensions: ["mrpack", "zip"] }],
        });
        if (path) {
          finish();
          await library.imports.fromFiles([path]);
        }
      } else {
        const chosen = pick === "fps" ? loaders.target : null;
        const instance = await createInstance(
          chosen ? t("welcome.fpsName", { version }) : version,
          version,
          chosen,
          chosen ? FPS_MODS[chosen.loader] : [],
        );
        finish();
        await goto(instanceHref(instance.id));
      }
    } catch (err) {
      error = describeError(err);
    } finally {
      working = false;
    }
  }
</script>

{#snippet libraryPreview(pretty: boolean)}
  <span class={["preview", { pretty }]} aria-hidden="true">
    <span class="preview-title">{t("instances.title")}</span>
    <span class="last-game">
      <span class="launch">
        <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 2v8l7-4z" /></svg>
        {t("instances.play")}
      </span>
    </span>
    <span class="next-game"></span>
  </span>
{/snippet}

{#snippet arrow()}
  <svg class="arrow" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6" /></svg>
{/snippet}

{#snippet check()}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 12.5l4 4 8-9" /></svg>
{/snippet}

<dialog
  bind:this={dialog}
  class="{step}-step"
  aria-labelledby={titleId}
  aria-busy={working}
  closedby="none"
  oncancel={(event) => event.preventDefault()}
>
  <ol class="steps">
    {#each STEPS as name, index (name)}
      {const done = $derived(STEPS.indexOf(step) > index)}
      <li
        class={{ current: step === name, done }}
        aria-current={step === name ? "step" : undefined}
      >
        <span class="dot">
          {#if done}
            {@render check()}
          {:else}
            {index + 1}
          {/if}
        </span>
        {t(`welcome.steps.${name}`)}
      </li>
    {/each}
  </ol>

  {#if step === "look"}
    <h2 id={titleId}>{t("welcome.title")}</h2>
    <p class="lead">{t("welcome.lead")}</p>
    <div class="looks">
      <button type="button" class="look" aria-pressed={beautiful} onclick={() => chooseLook(true)}>
        {@render libraryPreview(true)}
        <span class="tick">{@render check()}</span>
        <strong>{t("welcome.beautiful")}</strong>
        <span class="hint">{t("welcome.beautifulHint")}</span>
        {#if gpu && !gpu.weak}
          <span class="tag">{t("welcome.gpuFine")}</span>
        {/if}
      </button>
      <button
        type="button"
        class="look"
        aria-pressed={!beautiful}
        onclick={() => chooseLook(false)}
      >
        {@render libraryPreview(false)}
        <span class="tick">{@render check()}</span>
        <strong>{t("welcome.fast")}</strong>
        <span class="hint">{t("welcome.fastHint")}</span>
        {#if gpu?.weak}
          <span class="tag">{t("welcome.gpuAdvice", { gpu: gpu.name })}</span>
        {/if}
      </button>
    </div>
    <div class="foot">
      <div class="language">
        <label class="sr-only" for="{titleId}-language">{t("welcome.language")}</label>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c2.3 2.4 3.5 5.2 3.5 8.5s-1.2 6.1-3.5 8.5c-2.3-2.4-3.5-5.2-3.5-8.5s1.2-6.1 3.5-8.5z"
          />
        </svg>
        <LocaleSelect id="{titleId}-language" bind:failed={languageFailed} />
      </div>
      <div class="grow">
        {#if languageFailed}
          <p class="error reveal" role="alert">{t("settings.languageError")}</p>
        {/if}
      </div>
      <!-- svelte-ignore a11y_autofocus -->
      <button
        type="button"
        class="pill-button primary go"
        autofocus
        onclick={() => (step = "account")}
      >
        {t("welcome.next")}
        {@render arrow()}
      </button>
    </div>
  {:else if step === "account"}
    {#if session.loading || session.loadFailed}
      <h2 id={titleId}>{t("account.menu")}</h2>
      {#if session.loading}
        <div class="waiting" aria-busy="true">
          <span class="moon"><MoonPhase percent={50} /></span>
        </div>
      {:else}
        <p class="lead" role="alert">{t("account.loadFailed")}</p>
        <div class="foot">
          <button type="button" class="link" onclick={showPacks}>
            {t("welcome.skip")}
          </button>
          <span class="grow"></span>
          <button
            type="button"
            class="pill-button primary go"
            {@attach focusAction}
            onclick={() => loadAccounts()}
          >
            {t("account.retry")}
          </button>
        </div>
      {/if}
    {:else if account}
      <div class="hello">
        <PlayerHead skin={account.skin} name={account.name} size={72} />
        <div>
          <h2 id={titleId}>{t("welcome.hello", { name: account.name })}</h2>
          <p class="lead">{t("welcome.helloLead")}</p>
        </div>
      </div>
      <div class="foot">
        <span class="grow"></span>
        <button
          type="button"
          class="pill-button primary go"
          {@attach focusAction}
          onclick={showPacks}
        >
          {t("welcome.next")}
          {@render arrow()}
        </button>
      </div>
    {:else if session.signingIn}
      <h2 id={titleId}>{t("welcome.waitingTitle")}</h2>
      <p class="waiting" role="status">
        <span class="moon" aria-hidden="true"><MoonPhase percent={50} /></span>
        {t("welcome.waitingLead")}
      </p>
      <div class="foot">
        <button type="button" class="link" {@attach focusAction} onclick={() => cancelSignIn()}>
          {t("welcome.cancel")}
        </button>
      </div>
    {:else}
      <h2 id={titleId}>{t("welcome.signInTitle")}</h2>
      <p class="lead">{t("welcome.signInLead")}</p>
      <div class="sign-in">
        <button type="button" class="microsoft" {@attach focusAction} onclick={() => signIn()}>
          <svg viewBox="0 0 21 21" aria-hidden="true">
            <rect x="0" y="0" width="10" height="10" fill="#f25022" />
            <rect x="11" y="0" width="10" height="10" fill="#7fba00" />
            <rect x="0" y="11" width="10" height="10" fill="#00a4ef" />
            <rect x="11" y="11" width="10" height="10" fill="#ffb900" />
          </svg>
          {session.error ? t("welcome.retry") : t("welcome.signIn")}
        </button>
        <button
          type="button"
          class="link"
          aria-describedby="{titleId}-later"
          onclick={() => {
            session.error = null;
            showPacks();
          }}
        >
          {t("welcome.signInLater")}
        </button>
      </div>
      <p class="note" id="{titleId}-later">{t("welcome.skipHint")}</p>
      {#if session.error}
        <div class="problem">
          <SignInProblem error={session.error} actions={false} />
        </div>
      {/if}
    {/if}
  {:else}
    <h2 id={titleId}>{t("welcome.packTitle")}</h2>
    <p class="lead">{t("welcome.packLead")}</p>
    <div class="picks" inert={working}>
      {#each PICKS as option (option.value)}
        <button
          type="button"
          class="pick"
          {@attach option.value === "vanilla" ? focusAction : undefined}
          aria-pressed={pick === option.value}
          onclick={() => choosePack(option.value)}
        >
          {#if option.cover}
            <span class="cover" style:background={COVERS[option.cover]}></span>
          {:else}
            <span class="cover file" aria-hidden="true">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M12 4.5v10M8 10.5l4 4 4-4M5 19.5h14" />
              </svg>
            </span>
          {/if}
          <span class="tick">{@render check()}</span>
          <strong>{t(PICK_TEXT[option.value].title)}</strong>
          <span class="hint">{t(PICK_TEXT[option.value].hint)}</span>
          {#if option.value === "fps"}
            <span class="tag">{t("welcome.fpsTag")}</span>
          {/if}
        </button>
      {/each}
    </div>

    {#if needsVersion}
      <div class="block" inert={working}>
        <div class="heading">
          <strong>{t("welcome.version")}</strong>
          <span>{versionHint}</span>
        </div>
        {#if versionError}
          <div class="retry">
            <span role="alert">{versionError}</span>
            <button type="button" class="link" onclick={retryOptions}>{t("account.retry")}</button>
          </div>
        {:else if !version}
          <p class="loading" role="status">{t("create.loadingVersions")}</p>
        {:else}
          <div class="chips">
            {#each chips as id (id)}
              <button
                type="button"
                class="chip"
                aria-pressed={version === id}
                onclick={() => chooseVersion(id)}
              >
                {id}
                {#if id === latest?.id}
                  <small>{t("welcome.versionNew")}</small>
                {/if}
              </button>
            {/each}
            <div class={["other", { chosen: other }]}>
              <label class="sr-only" for="{titleId}-version">{t("welcome.versionOther")}</label>
              <Select
                id="{titleId}-version"
                bind:value={() => (other ? version : ""), chooseVersion}
                placeholder={t("welcome.versionOther")}
                options={releases.map((entry) => ({ value: entry.id, label: entry.id }))}
              />
            </div>
          </div>
          {#if pick === "fps"}
            <div class="heading second">
              <strong>{t("welcome.loader")}</strong>
              {#if loaders.error}
                <span role="alert">{loaders.error}</span>
              {:else}
                <span role="status">
                  {loader
                    ? loaderHint
                    : t(loaders.loading ? "welcome.loaderChecking" : "welcome.noLoaders")}
                </span>
              {/if}
              {#if loaders.failed.length}
                <button
                  type="button"
                  class="link"
                  onclick={retryOptions}
                  title={loaders.failed.map((name) => LOADER_NAMES[name]).join(", ")}
                >
                  {t("account.retry")}
                </button>
              {/if}
            </div>
            <div class="chips">
              {#each loaders.options as name (name)}
                <button
                  type="button"
                  class="chip"
                  aria-pressed={loader === name}
                  aria-busy={loaders.pending(name)}
                  disabled={!loaders.available(name)}
                  onclick={() => {
                    loaders.choose(name);
                    error = null;
                  }}
                >
                  {LOADER_NAMES[name]}
                  {#if name === "fabric" && loaders.available(name)}
                    <small>{t("welcome.loaderRecommended")}</small>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    {:else}
      <p class="block note-block">
        {pick === "pack" ? t("welcome.packNote") : t("welcome.fileNote")}
      </p>
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="foot">
      <button type="button" class="link" disabled={working} onclick={finish}>
        {t("welcome.skip")}
      </button>
      <span class="grow"></span>
      <button type="button" class="pill-button primary go" disabled={!ready} onclick={start}>
        {pick === "pack"
          ? t("welcome.openCatalog")
          : pick === "file"
            ? t("welcome.chooseFile")
            : t("welcome.create")}
        {@render arrow()}
      </button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(860px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    margin: auto;
    padding: 30px 36px 30px;
    overflow-y: auto;
    border: none;
    border-radius: 30px;
    background: var(--surface-strong);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      0 0 0 1px var(--border),
      0 40px 80px -30px rgb(0 0 0 / 0.6);
    color: var(--text);
    backdrop-filter: var(--glass);
  }

  /* Reserve space for the loader row so the cards stay under the pointer. */
  .pack-step[open] {
    display: flex;
    flex-direction: column;
    min-height: min(640px, calc(100vh - 48px));
    padding: 20px 30px;
    border-radius: 24px;
  }

  .pack-step > * {
    flex-shrink: 0;
  }

  .look-step {
    width: min(780px, calc(100vw - 48px));
    padding-bottom: 28px;
    border-radius: 24px;
  }

  :global(:root[data-style="solid"]) dialog {
    background: var(--surface-solid);
  }

  dialog::backdrop {
    background: color-mix(in srgb, var(--background) 45%, transparent);
    backdrop-filter: blur(8px);
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .steps {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 0 0 22px;
    padding: 0;
    list-style: none;
    color: var(--text-muted);
    font-size: 13px;
    font-weight: 800;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .steps li + li::before {
    width: 28px;
    height: 2px;
    border-radius: 2px;
    background: var(--border);
    content: "";
  }

  .steps .current {
    color: var(--text);
  }

  .dot {
    display: grid;
    flex: none;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--field);
    font-size: 12px;
  }

  .current .dot {
    background: var(--accent);
    color: var(--accent-text);
  }

  .done .dot {
    background: var(--accent-soft);
    color: var(--accent-fg);
  }

  .dot svg {
    width: 14px;
    height: 14px;
    stroke-width: 2.4;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 34px;
    font-weight: var(--display-weight);
    line-height: 1.15;
    letter-spacing: -0.015em;
  }

  .lead {
    max-width: 640px;
    margin: 10px 0 0;
    color: var(--text-2);
    font-size: 15px;
    font-weight: 650;
    line-height: 1.5;
  }

  .pack-step .steps {
    margin-bottom: 14px;
  }

  .pack-step h2 {
    font-size: 30px;
  }

  .pack-step .lead {
    margin-top: 6px;
  }

  .look-step h2 {
    line-height: 1.1;
  }

  .look-step .lead {
    max-width: 600px;
    font-size: 16px;
    line-height: 1.45;
  }

  .looks,
  .picks {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
    margin-top: 24px;
  }

  .picks {
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-block: 16px;
  }

  .look,
  .pick {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 10px 10px 18px;
    border: none;
    border-radius: 24px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text);
    text-align: left;
    transition:
      box-shadow 200ms var(--ease),
      transform 260ms var(--spring);
  }

  .look {
    gap: 12px;
    padding: 12px 12px 18px;
    border-radius: var(--radius-lg);
  }

  .look:hover,
  .pick:hover {
    transform: translateY(-2px);
  }

  .look[aria-pressed="true"],
  .pick[aria-pressed="true"] {
    box-shadow:
      inset 0 0 0 2px var(--accent),
      0 6px 16px -10px color-mix(in srgb, var(--accent) 42%, transparent);
  }

  .look strong,
  .pick strong {
    margin: 6px 10px 0;
    font-size: 19px;
    font-weight: 800;
  }

  .pick strong {
    font-size: 17px;
  }

  .look strong {
    margin: 0 8px;
    font-weight: 900;
  }

  .hint {
    margin: 0 10px;
    color: var(--text-2);
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.45;
  }

  .pick .hint {
    font-size: 13px;
  }

  .look .hint {
    margin-inline: 8px;
    font-size: 14px;
    font-weight: 650;
    line-height: 1.4;
  }

  .tag {
    margin: 4px 10px 0;
    padding: 4px 11px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent-fg);
    font-size: 12px;
    font-weight: 800;
  }

  .pick .tag {
    position: absolute;
    top: 18px;
    left: 18px;
    max-width: calc(100% - 74px);
    margin: 0;
    padding: 4px 8px;
    background: rgb(20 18 42 / 0.86);
    color: #fff;
    line-height: 1.2;
  }

  .tick {
    position: absolute;
    top: 20px;
    right: 20px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    opacity: 0;
    transform: scale(0.6);
    transition:
      opacity 150ms var(--ease),
      transform 260ms var(--spring);
  }

  [aria-pressed="true"] > .tick {
    opacity: 1;
    transform: none;
  }

  .look .tick {
    top: 22px;
    right: 22px;
  }

  .tick svg {
    width: 16px;
    height: 16px;
    stroke-width: 2.6;
  }

  .preview {
    display: grid;
    flex: none;
    grid-template-columns: 2fr 1fr;
    grid-template-rows: 20px 1fr;
    gap: 8px;
    width: 100%;
    height: 146px;
    padding: 14px 16px;
    border-radius: var(--radius-md);
    background: var(--background);
  }

  .pretty {
    background:
      radial-gradient(ellipse at 28% 0%, #534891, transparent 62%),
      radial-gradient(ellipse at 88% 55%, #215161, transparent 53%), #17142e;
    color: #ffffff;
  }

  .preview-title {
    grid-column: 1 / -1;
    font-family: var(--font-display);
    font-size: 15px;
    font-weight: var(--display-weight);
  }

  .last-game,
  .next-game {
    display: flex;
    align-items: flex-end;
    padding: 8px;
    border-radius: 9px;
    background:
      linear-gradient(transparent 30%, rgb(10 8 26 / 0.72)),
      url("/covers/moonlit.png") center / cover;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.15);
    image-rendering: pixelated;
  }

  .next-game {
    background: url("/covers/plains.png") center / cover;
  }

  .launch {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 10px;
    border-radius: 7px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 10px;
    font-weight: 800;
  }

  .launch svg {
    width: 10px;
    height: 10px;
    fill: currentColor;
    stroke: none;
  }

  .cover {
    display: grid;
    place-items: center;
    width: 100%;
    height: 84px;
    border-radius: 16px;
    color: var(--text-2);
    image-rendering: pixelated;
  }

  .cover.file {
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .cover svg {
    width: 24px;
    height: 24px;
    stroke-width: 1.8;
  }

  .block {
    margin-block: auto;
    padding: 16px 18px;
    border-radius: 22px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
  }

  .note-block {
    color: var(--text-2);
    font-size: 14px;
    font-weight: 650;
  }

  .loading,
  .retry {
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 38px;
    margin: 8px 0 0;
    color: var(--text-2);
    font-size: 14px;
    font-weight: 650;
  }

  .heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 12px;
  }

  .heading.second {
    margin-top: 16px;
  }

  .heading strong {
    font-size: 15px;
    font-weight: 800;
  }

  .heading span {
    color: var(--text-muted);
    font-size: 13px;
    font-weight: 650;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    padding: 0 16px;
    border: none;
    border-radius: 999px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    color: var(--text);
    font-size: 14.5px;
    font-weight: 800;
    transition:
      background 150ms var(--ease),
      transform 260ms var(--spring);
  }

  .chip[aria-pressed="true"] {
    background: var(--accent);
    box-shadow: 0 8px 18px -10px color-mix(in srgb, var(--accent) 80%, transparent);
    color: var(--accent-text);
  }

  .chip:disabled {
    background: transparent;
    color: var(--text-muted);
    opacity: 0.55;
  }

  .chip[aria-busy="true"] {
    box-shadow: inset 0 0 0 1px var(--border);
    cursor: progress;
  }

  .chip:hover:enabled {
    background: var(--surface-hover);
  }

  .chip:active:enabled {
    transform: scale(0.96);
  }

  .chip small {
    font-size: 11px;
    font-weight: 750;
    opacity: 0.8;
  }

  .language {
    position: relative;
    width: 190px;
  }

  .language svg {
    position: absolute;
    z-index: 1;
    top: 50%;
    left: 14px;
    width: 17px;
    height: 17px;
    transform: translateY(-50%);
    color: var(--text-2);
    stroke-width: 1.8;
    pointer-events: none;
  }

  .language :global(.field) {
    height: 42px;
    padding-inline-start: 38px;
    border: none;
    border-radius: 999px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    font-weight: 700;
  }

  .other {
    width: 150px;
  }

  .other :global(.field) {
    height: 38px;
    border: none;
    border-radius: 999px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    font-weight: 800;
  }

  .other.chosen :global(.field) {
    background: var(--accent);
    color: var(--accent-text);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 24px;
  }

  .look-step .foot {
    gap: 12px;
    margin-top: 26px;
  }

  .pack-step .foot {
    margin-top: 18px;
  }

  .grow {
    flex: 1;
  }

  .go {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 22px;
    font-size: 15px;
  }

  .arrow {
    width: 18px;
    height: 18px;
    stroke-width: 2;
  }

  .link {
    height: 40px;
    padding: 0;
    border: none;
    background: none;
    color: var(--text);
    font-size: 14.5px;
    font-weight: 800;
  }

  .link:hover {
    color: var(--accent-fg);
  }

  .block .link {
    height: auto;
    min-height: 32px;
    color: var(--accent-fg);
  }

  .account-step {
    inset: 0;
    width: min(720px, calc(100vw - 48px));
    padding: 32px 238px 30px 34px;
    border-radius: 24px;
  }

  .account-step::before {
    position: absolute;
    z-index: -1;
    inset: 0 0 0 auto;
    width: 280px;
    background: url("/covers/moonlit.png") 76% center / cover;
    mask-image: linear-gradient(to right, transparent, black 44%);
    pointer-events: none;
    content: "";
  }

  :global(:root[data-theme="light"]) .account-step::before {
    background-image: url("/covers/plains.png");
    background-position-x: 7%;
  }

  .account-step h2 {
    font-size: 30px;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }

  .account-step .lead {
    max-width: 390px;
    text-wrap: balance;
  }

  .sign-in {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 20px;
    margin-top: 24px;
  }

  .note {
    max-width: 404px;
    margin: 16px 0 0;
    color: var(--text-muted);
    font-size: 14px;
    font-weight: 600;
    line-height: 1.45;
    text-wrap: balance;
  }

  .microsoft {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 46px;
    padding: 8px 20px;
    border: none;
    border-radius: 999px;
    background: #ffffff;
    box-shadow:
      inset 0 0 0 1px rgb(27 26 44 / 0.14),
      0 3px 8px rgb(0 0 0 / 0.1);
    color: #1b1a2c;
    font-size: 15px;
    font-weight: 800;
    transition: transform 260ms var(--spring);
  }

  .microsoft:hover {
    transform: translateY(-1px);
  }

  .microsoft:active {
    transform: scale(0.97);
  }

  .microsoft svg {
    flex: none;
    width: 19px;
    height: 19px;
    stroke: none;
  }

  .waiting {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 16px 0 0;
    color: var(--text-2);
    font-size: 14px;
    font-weight: 750;
  }

  .moon {
    display: flex;
    flex: none;
    color: var(--gold);
    animation: pulse 1.6s ease-in-out infinite var(--loop-state);
  }

  @keyframes pulse {
    50% {
      opacity: 0.45;
    }
  }

  .hello {
    display: flex;
    align-items: center;
    gap: 24px;
    margin-top: 8px;
  }

  .hello :global(.head) {
    border-radius: 18px;
  }

  .problem {
    max-width: 520px;
    margin-top: 20px;
    padding: 16px;
    border-radius: 20px;
    background: var(--surface);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
  }

  .error {
    margin: 14px 0 0;
    color: var(--danger-text);
    font-size: 13.5px;
    font-weight: 700;
  }

  .foot .error {
    margin: 0;
  }

  @media (max-width: 720px), (max-height: 460px) {
    .account-step {
      width: min(520px, calc(100vw - 32px));
      padding: 22px 24px;
    }

    .account-step::before {
      display: none;
    }
  }

  @media (max-width: 760px) {
    .picks {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-height: 690px) {
    .pack-step[open] {
      min-height: min(520px, calc(100vh - 48px));
      padding: 16px 24px;
    }

    .pack-step .steps {
      margin-bottom: 10px;
    }

    .pack-step .lead {
      display: none;
    }

    .picks {
      margin-block: 12px;
    }

    .pick {
      gap: 4px;
      padding: 8px 8px 12px;
      border-radius: 18px;
    }

    .pick .hint,
    .pick strong {
      margin-inline: 6px;
      line-height: 1.3;
    }

    .cover {
      height: 56px;
      border-radius: 12px;
    }

    .pick .tick {
      top: 14px;
      right: 14px;
      width: 24px;
      height: 24px;
    }

    .pick .tag {
      top: 14px;
      left: 14px;
      max-width: calc(100% - 58px);
    }

    .block {
      padding: 12px 16px;
      border-radius: 18px;
    }

    .heading.second,
    .pack-step .foot {
      margin-top: 12px;
    }

    .chips {
      margin-top: 6px;
    }
  }

  @media (max-width: 620px) {
    .look-step {
      width: calc(100vw - 24px);
      padding-inline: 20px;
    }
  }

  @media (max-width: 470px) {
    .look-step .steps li + li::before {
      width: 12px;
    }

    .looks {
      grid-template-columns: 1fr;
    }

    .look-step .foot {
      flex-wrap: wrap;
    }
  }

  @media (max-height: 620px) {
    .look-step {
      padding-block: 20px;
    }

    .look-step .steps {
      margin-bottom: 14px;
    }

    .looks,
    .look-step .foot {
      margin-top: 16px;
    }

    .preview {
      height: 108px;
      padding: 10px 12px;
    }
  }
</style>
