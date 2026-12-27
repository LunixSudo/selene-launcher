<script lang="ts" module>
  const SECTIONS = ["appearance", "game", "downloads", "general"] as const;
  type Section = (typeof SECTIONS)[number];
  /** Keep the selected tab when the player leaves Settings and comes back. */
  let lastSection: Section = "appearance";
</script>

<script lang="ts">
  import { onMount, tick } from "svelte";
  import BackdropPicker from "#lib/components/BackdropPicker.svelte";
  import BackLink from "#lib/components/BackLink.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import LocaleSelect from "#lib/components/LocaleSelect.svelte";
  import ReportDialog from "#lib/components/ReportDialog.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import Select from "#lib/components/Select.svelte";
  import StylePresets from "#lib/components/StylePresets.svelte";
  import { openExternal } from "#lib/external-links.svelte.ts";
  import { CHECKED_LOCALES, locale, t } from "#lib/i18n/index.svelte.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { local } from "#lib/local-servers.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { backdropPreview } from "#lib/state/backdrop-preview.svelte.ts";
  import { uninstallLauncher } from "#lib/state/exit.ts";
  import {
    launcherSettings as launcher,
    WINDOW_SIZE,
  } from "#lib/state/launcher-settings.svelte.ts";
  import {
    ACCENTS,
    type Accent,
    AFTER_LAUNCH,
    BACKDROPS,
    FONTS,
    STYLES,
    settings,
    THEMES,
  } from "#lib/state/settings.svelte.ts";
  import { checkForUpdate, launcherUpdate, updateLabel } from "#lib/state/update.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";
  import { snapshot } from "$app/navigation";

  const REPOSITORY_URL = "https://github.com/LunixSudo/selene-launcher/blob/main";
  const SPEEDS_MB = ["unlimited", "1", "2", "5", "10", "25"];

  const config = $derived(launcher.config);
  const transferring = $derived(launcher.loading || launcher.saving || launcher.transferring);
  let languageFailed = $state(false);
  let confirmingUninstall = $state(false);
  let reporting = $state(false);
  let section = $state<Section>(lastSection);
  let positions = $state.raw<Partial<Record<Section, { top: number }>>>({});
  snapshot({
    id: "settings-sections",
    capture: () => ({ section, positions }),
    restore: (view) => {
      section = view.section;
      positions = view.positions;
    },
  });

  function sectionScroll(node: HTMLElement) {
    positions[section] ??= { top: 0 };
    return scrollFade(node, positions[section]);
  }

  let paperAvailable = $state(false);
  onMount(() => {
    void local.paperBuilds().then(
      (versions) => (paperAvailable = versions.length > 0),
      () => (paperAvailable = false),
    );
  });

  async function checkUpdates(button: HTMLButtonElement) {
    const row = button.closest(".row");
    await checkForUpdate();
    await tick();
    row?.scrollIntoView({ block: "nearest" });
  }

  $effect(() => {
    lastSection = section;
  });

  const sections = $derived(
    SECTIONS.map((value) => ({ value, label: t(`settings.sections.${value}`) })),
  );

  const DEFAULT_SIZE = { width: 1280, height: 720 };
  const DIMENSIONS = ["width", "height"] as const;

  /** Minecraft's built-in languages, listed by their in-game codes. */
  const GAME_LANGUAGES = [
    "en_us",
    "ru_ru",
    "uk_ua",
    "be_by",
    "kk_kz",
    "de_de",
    "fr_fr",
    "es_es",
    "it_it",
    "pt_br",
    "pl_pl",
    "cs_cz",
    "tr_tr",
    "nl_nl",
    "sv_se",
    "fi_fi",
    "zh_cn",
    "zh_tw",
    "ja_jp",
    "ko_kr",
  ];
  const gameLanguageOptions = $derived.by(() => {
    const names = new Intl.DisplayNames([locale()], { type: "language" });
    const named = GAME_LANGUAGES.map((code) => {
      const [language = code] = code.split("_", 1);
      const tag = code.replace("_", "-");
      const name = names.of(language === "zh" || language === "pt" ? tag : language) ?? code;
      return { value: code, label: name.charAt(0).toLocaleUpperCase(locale()) + name.slice(1) };
    });
    return [{ value: "system", label: t("settings.gameLanguageSystem") }, ...named];
  });
  const speedOptions = $derived(
    SPEEDS_MB.map((value) => ({
      value,
      label:
        value === "unlimited"
          ? t("settings.unlimited")
          : t("settings.megabytesPerSecond", { count: value }),
    })),
  );

  onMount(() => {
    void launcher.load();
    void launcher.loadAbout();
  });

  const themes = $derived(THEMES.map((value) => ({ value, label: t(`settings.themes.${value}`) })));
  const afterLaunch = $derived(
    AFTER_LAUNCH.map((value) => ({ value, label: t(`settings.afterLaunchOptions.${value}`) })),
  );
</script>

<section class="page">
  <header>
    <BackLink />
    <div class="heading">
      <h1 class="page-title">{t("settings.title")}</h1>
      <Segmented
        bind:value={section}
        options={sections}
        name="settings-section"
        label={t("settings.title")}
      />
    </div>
  </header>

  {#if launcher.loadError || launcher.saveError}
    <div class="save-error" role="alert">
      <span>{launcher.loadError || launcher.saveError}</span>
      <button
        type="button"
        class="pill-button"
        disabled={transferring}
        onclick={() => (launcher.loadError ? launcher.load() : launcher.retrySave())}
      >
        {t("account.retry")}
      </button>
    </div>
  {/if}
  {#if launcher.actionError}
    <p class="save-error" role="alert">{launcher.actionError}</p>
  {/if}
  {#if launcher.loading && !config && (section === "game" || section === "downloads")}
    <p role="status">{t("instance.loadingMore")}</p>
  {/if}

  {#key section}
    <div class="content reveal-panel" inert={launcher.transferring} {@attach sectionScroll}>
      {#if section === "appearance"}
        <section class="panel">
          <h2 class="sr-only">{t("settings.appearance")}</h2>

          <div class="row presets">
            <div>
              <h3>{t("settings.presets")}</h3>
              <p>{t("settings.presetsHint")}</p>
            </div>
            <StylePresets />
          </div>

          <div class="row colors">
            <div class="choice">
              <h3>{t("settings.theme")}</h3>
              <Segmented
                bind:value={settings.theme}
                options={themes}
                name="theme"
                label={t("settings.theme")}
              />
            </div>
            <div class="choice">
              <h3>{t("settings.accent")}</h3>
              <div class="accents" role="radiogroup" aria-label={t("settings.accent")}>
                {#each Object.entries(ACCENTS) as [name, color] (name)}
                  <label class="accent" style:--swatch={color}>
                    <input
                      type="radio"
                      name="accent"
                      value={name}
                      bind:group={settings.accent}
                      aria-label={t(`settings.accents.${name as Accent}`)}
                      {@attach tooltip(t(`settings.accents.${name as Accent}`))}
                    >
                    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8l3.5 3.5L13 5" /></svg>
                  </label>
                {/each}
              </div>
            </div>
          </div>

          <div class="row column">
            <div>
              <h3>{t("settings.style")}</h3>
              <p>{t("settings.styleHint")}</p>
            </div>
            <div class="styles" role="radiogroup" aria-label={t("settings.style")}>
              {#each STYLES as style (style)}
                <label class="style radio-card {style}">
                  <input type="radio" name="style" value={style} bind:group={settings.style}>
                  <span class="preview" aria-hidden="true">
                    <span class="window">
                      <span class="brand"><img src="/favicon.png" alt="">Selene</span>
                      <span class="mini-instance">
                        <img src="/covers/plains.png" alt="">
                        <span class="lines"></span>
                        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3v10l8-5z" /></svg>
                      </span>
                    </span>
                  </span>
                  <span class="name">
                    {t(`settings.styles.${style}`)}
                    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8l3.5 3.5L13 5" /></svg>
                  </span>
                </label>
              {/each}
            </div>
          </div>
        </section>

        <section class="panel">
          <h2 class="sr-only">{t("settings.effects")}</h2>
          <div class="row column">
            <div class="backdrop-heading">
              <div>
                <h3>{t("settings.backdrop")}</h3>
                <p>{t("settings.backdropHint")}</p>
              </div>
              <button
                type="button"
                class="pill-button"
                aria-haspopup="dialog"
                onclick={() => backdropPreview.open()}
              >
                <svg
                  width="16"
                  height="16"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linecap="round"
                  aria-hidden="true"
                >
                  <path d="M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5" />
                </svg>
                {t("settings.previewBackdrop")}
              </button>
            </div>
            <BackdropPicker
              bind:value={settings.backdrop}
              options={BACKDROPS}
              name="backdrop"
              label={t("settings.backdrop")}
            />
          </div>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.motion")}</h3>
              <p id="motion-hint">{t("settings.motionHint")}</p>
            </div>
            <input
              class="switch"
              type="checkbox"
              role="switch"
              aria-checked={settings.motion}
              aria-label={t("settings.motion")}
              aria-describedby="motion-hint"
              bind:checked={settings.motion}
            >
          </label>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.clickSound")}</h3>
              <p>{t("settings.clickSoundHint")}</p>
            </div>
            <input class="switch" type="checkbox" bind:checked={settings.clickSound}>
          </label>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.scrollFade")}</h3>
              <p>{t("settings.scrollFadeHint")}</p>
            </div>
            <input class="switch" type="checkbox" bind:checked={settings.scrollFade}>
          </label>
        </section>

        <section class="panel">
          <h2 class="panel-title">{t("settings.fonts")}</h2>
          <div class="row column">
            <div class="fonts" role="radiogroup" aria-label={t("settings.fonts")}>
              {#each FONTS as font (font)}
                <label class="font radio-card" data-font={font}>
                  <input type="radio" name="font" value={font} bind:group={settings.font}>
                  <span class="sample" aria-hidden="true">Аа</span>
                  <span class="font-name">{t(`settings.fontNames.${font}`)}</span>
                </label>
              {/each}
            </div>
          </div>
        </section>
      {/if}

      {#if section === "game"}
        <section class="panel">
          <h2 class="panel-title">{t("settings.game")}</h2>
          {#if config}
            {const window = $derived(config.gameWindow)}
            <label class="row switch-row">
              <div>
                <h3>{t("launchOptions.fullscreen")}</h3>
                <p>{t("launchOptions.fullscreenHint")}</p>
              </div>
              <input
                class="switch"
                type="checkbox"
                checked={window.mode === "fullscreen"}
                onchange={(event) =>
                  launcher.setGameWindow(
                    event.currentTarget.checked ? { mode: "fullscreen" } : { mode: "standard" },
                  )}
              >
            </label>
            <label class="row switch-row">
              <div>
                <h3>{t("launchOptions.customSize")}</h3>
                <p>{t("launchOptions.customSizeHint")}</p>
              </div>
              <input
                class="switch"
                type="checkbox"
                checked={window.mode === "custom"}
                onchange={(event) =>
                  launcher.setGameWindow(
                    event.currentTarget.checked
                      ? { mode: "custom", ...DEFAULT_SIZE }
                      : { mode: "standard" },
                  )}
              >
            </label>
            {#if window.mode === "custom"}
              <div class="row size reveal">
                {#each DIMENSIONS as side (side)}
                  {#if side === "height"}
                    <span class="times" aria-hidden="true">×</span>
                  {/if}
                  <label class="form-field">
                    <span>{t(`launchOptions.${side}`)}</span>
                    <input
                      type="number"
                      min={WINDOW_SIZE.min}
                      max={WINDOW_SIZE.max}
                      required
                      value={window[side]}
                      onchange={(event) => {
                        const input = event.currentTarget;
                        if (!input.validity.valid) input.value = String(window[side]);
                        else void launcher.resize(side, input.valueAsNumber);
                      }}
                    >
                  </label>
                {/each}
              </div>
            {/if}
          {/if}
          <div class="row">
            <div>
              <h3>{t("settings.afterLaunch")}</h3>
              <p>{t("settings.afterLaunchHint")}</p>
            </div>
            <Segmented
              bind:value={settings.afterLaunch}
              options={afterLaunch}
              name="after-launch"
              label={t("settings.afterLaunch")}
            />
          </div>
          {#if settings.afterLaunch === "minimize"}
            <label class="row switch-row reveal">
              <div>
                <h3>{t("settings.restoreAfterGame")}</h3>
                <p>{t("settings.restoreAfterGameHint")}</p>
              </div>
              <input class="switch" type="checkbox" bind:checked={settings.restoreAfterGame}>
            </label>
          {/if}
          {#if config}
            <label class="row switch-row">
              <div>
                <h3>{t("settings.highPerformanceGpu")}</h3>
                <p>{t("settings.highPerformanceGpuHint")}</p>
              </div>
              <input
                class="switch"
                type="checkbox"
                checked={config.highPerformanceGpu}
                onchange={(event) =>
                  launcher.save({ highPerformanceGpu: event.currentTarget.checked })}
              >
            </label>
          {/if}
          {#if config}
            {const current = $derived(config)}
            <div class="row">
              <div>
                <h3>{t("settings.gameLanguage")}</h3>
                <p>{t("settings.gameLanguageHint")}</p>
              </div>
              <div class="select">
                <Select
                  bind:value={
                    () => current.gameLanguage ?? "system",
                    (value) => launcher.save({ gameLanguage: value === "system" ? null : value })
                  }
                  options={gameLanguageOptions}
                />
              </div>
            </div>
          {/if}
          <div class="row">
            <div>
              <h3>{t("settings.dataFolder")}</h3>
              <p>{t("settings.dataFolderHint")}</p>
            </div>
            <button type="button" class="button" onclick={() => launcher.run("openDataFolder")}>
              {t("instances.openFolder")}
            </button>
          </div>
          <div class="row">
            <div>
              <h3>{t("settings.transfer")}</h3>
              <p>{t("settings.transferHint")}</p>
            </div>
            <div class="buttons">
              <button
                type="button"
                class="button"
                disabled={transferring || !config}
                onclick={() => launcher.transfer("export")}
              >
                {t("settings.exportSettings")}
              </button>
              <button
                type="button"
                class="button"
                disabled={transferring}
                onclick={() => launcher.transfer("import")}
              >
                {t("settings.importSettings")}
              </button>
            </div>
          </div>
          <div class="row">
            <div>
              <h3>{t("settings.problem")}</h3>
              <p>{t("settings.problemHint")}</p>
            </div>
            <div class="buttons">
              <button type="button" class="button" onclick={() => launcher.run("openLogsFolder")}>
                {t("settings.openLogs")}
              </button>
              <button
                type="button"
                class="button"
                aria-haspopup="dialog"
                onclick={() => (reporting = true)}
              >
                {t("settings.report")}
              </button>
            </div>
          </div>
        </section>
      {/if}

      {#if section === "downloads"}
        {#if config}
          {const current = $derived(config)}
          <section class="panel">
            <h2 class="panel-title">{t("settings.downloads")}</h2>
            <label class="row switch-row">
              <div>
                <h3>{t("settings.autoUpdateMods")}</h3>
                <p>{t("settings.autoUpdateModsHint")}</p>
              </div>
              <input
                class="switch"
                type="checkbox"
                checked={config.autoUpdateMods}
                onchange={(event) => launcher.save({ autoUpdateMods: event.currentTarget.checked })}
              >
            </label>
            <label class="row switch-row">
              <div>
                <h3>{t("settings.autoUpdateJava")}</h3>
                <p>{t("settings.autoUpdateJavaHint")}</p>
              </div>
              <input
                class="switch"
                type="checkbox"
                checked={config.autoUpdateJava}
                onchange={(event) => launcher.save({ autoUpdateJava: event.currentTarget.checked })}
              >
            </label>
            <div class="row">
              <div>
                <h3>{t("settings.speedLimit")}</h3>
                <p>{t("settings.speedLimitHint")}</p>
              </div>
              <div class="select">
                <Select
                  bind:value={
                    () =>
                      current.speedLimitKib === null
                        ? "unlimited"
                        : String(current.speedLimitKib / 1024),
                    (value) =>
                      launcher.save({
                        speedLimitKib: value === "unlimited" ? null : Number(value) * 1024,
                      })
                  }
                  options={speedOptions}
                />
              </div>
            </div>
            {#if current.maxDownloads !== null}
              <div class="row reveal">
                <div>
                  <h3>{t("settings.maxDownloads")} · {current.maxDownloads}</h3>
                  <p>{t("settings.maxDownloadsHint")}</p>
                </div>
                <button
                  type="button"
                  class="button"
                  onclick={() => launcher.save({ maxDownloads: null })}
                >
                  {t("settings.auto")}
                </button>
              </div>
            {/if}
          </section>
        {/if}
        <section class="panel">
          <h2 class="panel-title">{t("update.title")}</h2>
          <label class="row switch-row">
            <div>
              <h3>{t("update.checkOnStart")}</h3>
              <p>{t("update.checkOnStartHint")}</p>
            </div>
            <input class="switch" type="checkbox" bind:checked={settings.checkUpdates}>
          </label>
          <div class="row">
            <div>
              <h3>Selene Launcher {launcher.version}</h3>
              {#if launcherUpdate.error}
                <p class="error" role="status">{launcherUpdate.error}</p>
              {:else if launcherUpdate.checked && !launcherUpdate.available}
                <p role="status">{t("update.upToDate")}</p>
              {/if}
            </div>
            {#if launcherUpdate.available}
              <button
                type="button"
                class="button primary"
                disabled={launcherUpdate.installing || launcherUpdate.checking}
                aria-haspopup="dialog"
                onclick={() => (launcherUpdate.open = true)}
              >
                {updateLabel(launcherUpdate.available)}
              </button>
            {:else}
              <button
                type="button"
                class="button"
                disabled={launcherUpdate.checking}
                onclick={(event) => checkUpdates(event.currentTarget)}
              >
                {launcherUpdate.checking ? t("update.checking") : t("update.checkNow")}
              </button>
            {/if}
          </div>
        </section>
      {/if}

      {#if section === "general"}
        <section class="panel">
          <h2 class="panel-title">{t("settings.general")}</h2>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.notifications")}</h3>
              <p>{t("settings.notificationsHint")}</p>
            </div>
            <input class="switch" type="checkbox" bind:checked={settings.notifications}>
          </label>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.discordStatus")}</h3>
              <p>{t("settings.discordStatusHint")}</p>
            </div>
            <input class="switch" type="checkbox" bind:checked={settings.discordStatus}>
          </label>
          {#if paperAvailable}
            <label class="row switch-row">
              <div>
                <h3>{s("paperInstall")}</h3>
                <p>{s("paperInstallHint")}</p>
              </div>
              <input class="switch" type="checkbox" bind:checked={settings.installPaperCompletions}>
            </label>
          {/if}
          <div class="row">
            <div>
              <h3>{t("settings.language")}</h3>
              {#if languageFailed}
                <p class="error reveal" role="alert">{t("settings.languageError")}</p>
              {:else if !CHECKED_LOCALES.includes(locale())}
                <p class="reveal">{t("settings.machineTranslation")}</p>
              {/if}
            </div>
            <div class="select">
              <LocaleSelect bind:failed={languageFailed} />
            </div>
          </div>
        </section>

        {#if launcher.canUninstall}
          <section class="panel">
            <div class="row">
              <div>
                <h3>{t("settings.uninstall")}</h3>
                <p>{t("settings.uninstallHint")}</p>
              </div>
              <button
                type="button"
                class="button danger"
                onclick={() => (confirmingUninstall = true)}
              >
                {t("settings.uninstallButton")}
              </button>
            </div>
          </section>
        {/if}

        <p class="legal">
          {t("settings.legal")}
          <button
            type="button"
            class="link"
            onclick={() =>
              openExternal(
                `${REPOSITORY_URL}/${locale() === "ru" ? "PRIVACY.ru.md" : "PRIVACY.md"}`,
              )}
          >
            {t("settings.privacy")}
          </button>
          ·
          <a class="link" href="/licenses">{t("licenses.title")}</a>
        </p>
      {/if}
    </div>
  {/key}
</section>

<ReportDialog bind:open={reporting} />

<ConfirmDialog
  bind:open={confirmingUninstall}
  title={t("settings.uninstallTitle")}
  message={t("settings.uninstallMessage")}
  confirmLabel={t("settings.uninstallButton")}
  onconfirm={uninstallLauncher}
/>

<style>
  .page {
    container-type: inline-size;
  }

  header {
    display: grid;
    gap: 4px;
    padding-top: 8px;
  }

  .heading,
  .choice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 16px;
  }

  .heading {
    justify-content: space-between;
  }

  .heading :global(.segmented) {
    max-width: 100%;
  }

  .heading :global(.segmented label) {
    text-align: center;
  }

  .row.size {
    justify-content: flex-start;
    align-items: end;
    gap: 10px;
  }

  .size .form-field {
    width: 120px;
  }

  /* A number input's default width can exceed its label and overlap the next field. */
  .size input {
    width: 100%;
    min-width: 0;
  }

  .times {
    padding-bottom: 8px;
    color: var(--text-muted);
  }

  .button.danger {
    color: var(--danger);
  }

  .button.danger:hover:enabled {
    background: var(--danger);
    color: #ffffff;
  }

  .legal {
    margin: 0 0 8px;
    padding: 0 18px;
    color: var(--text-muted);
    font-size: 12px;
  }

  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent-fg);
    text-decoration: underline;
    text-underline-offset: 2px;
    font-size: inherit;
    cursor: pointer;
  }

  .content {
    display: grid;
    grid-auto-rows: max-content;
    align-content: start;
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
    min-height: 0;
    margin-right: -12px;
    padding-right: 12px;
    padding-bottom: 16px;
    overflow-y: auto;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 14px 20px;
  }

  .row + .row {
    border-top: 1px solid var(--border);
  }

  .backdrop-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .backdrop-heading button {
    flex: none;
    gap: 8px;
  }

  .row.column {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }

  .row.presets {
    display: grid;
    grid-template-columns: minmax(270px, 1fr) minmax(430px, 1.15fr);
  }

  .colors {
    flex-wrap: wrap;
  }

  h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 800;
  }

  .row p {
    margin: 3px 0 0;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.4;
  }

  .row p.error {
    color: var(--danger-text);
  }

  .save-error {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0;
    color: var(--danger-text);
    font-size: 13px;
  }

  .styles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .style {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    cursor: pointer;
  }

  .preview {
    position: relative;
    display: block;
    height: clamp(80px, 10cqi, 110px);
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--background) url("/covers/snowfall.png") 28% 22% / cover;
    box-shadow: inset 0 0 0 1px var(--border);
    transition: box-shadow 150ms var(--ease);
  }

  /* Use the same landscape behind all three windows to make opacity easy to compare. */
  .window {
    position: absolute;
    inset: 20% 9% -8px 18%;
    padding: clamp(6px, 1cqi, 12px);
    border: 1px solid var(--edge-top);
    border-radius: var(--radius-sm) var(--radius-sm) 0 0;
    background: var(--surface-solid);
  }

  .glass .window {
    background: color-mix(in srgb, var(--surface-solid) 47%, transparent);
  }

  .mica .window {
    background: color-mix(in srgb, var(--surface-solid) 82%, transparent);
  }

  .brand,
  .mini-instance {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .brand {
    font-family: var(--font-display);
    font-weight: var(--display-weight);
    font-size: 11px;
  }

  .brand img {
    width: 14px;
    height: 14px;
  }

  .mini-instance {
    margin-top: clamp(5px, 0.9cqi, 12px);
    padding: 5px;
    border-radius: 7px;
    background: var(--field);
  }

  .mini-instance img {
    width: clamp(18px, 2.4cqi, 28px);
    aspect-ratio: 1;
    border-radius: 4px;
    object-fit: cover;
    image-rendering: pixelated;
  }

  .lines,
  .lines::after {
    width: 44%;
    height: 3px;
    border-radius: 3px;
    background: var(--text);
    opacity: 0.65;
  }

  .lines {
    margin-bottom: 7px;
  }

  .lines::after {
    display: block;
    transform: translateY(7px);
    content: "";
  }

  .mini-instance svg {
    flex: none;
    width: 25%;
    height: 16px;
    padding: 2px;
    margin-left: auto;
    border-radius: 999px;
    background: var(--accent);
    fill: var(--accent-text);
  }

  .style:hover .preview {
    box-shadow: 0 0 0 2px var(--text-muted);
  }

  .style:has(input:checked) .preview {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .style:has(input:focus-visible) .preview {
    outline: 2px solid var(--text);
    outline-offset: 4px;
  }

  .name {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 4px;
    color: var(--text-2);
    font-size: 14px;
    font-weight: 750;
  }

  .style:has(input:checked) .name {
    color: var(--text);
  }

  .name svg,
  .accent svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.3;
    stroke-linecap: round;
    stroke-linejoin: round;
    visibility: hidden;
  }

  .name svg {
    color: var(--accent-fg);
  }

  .accent input:checked + svg,
  .style:has(input:checked) .name svg {
    visibility: visible;
  }

  .accents {
    display: flex;
    gap: 12px;
    padding: 4px;
  }

  .accent {
    position: relative;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--swatch);
    color: var(--accent-text);
    cursor: pointer;
    transition: box-shadow 150ms var(--ease);
  }

  .accent input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .accent:hover {
    box-shadow: 0 0 0 3px var(--field);
  }

  .accent:has(input:checked) {
    box-shadow:
      0 0 0 2px var(--surface-solid),
      0 0 0 4px var(--accent-fg);
  }

  .accent:has(input:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: 6px;
  }

  .fonts {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .font {
    display: grid;
    justify-items: center;
    gap: 4px;
    padding: 12px 8px 10px;
    background: var(--field);
    border: 2px solid var(--border);
    border-radius: var(--radius-md);
    cursor: pointer;
    transition: border-color 150ms var(--ease);
  }

  .font:hover {
    border-color: var(--text-muted);
  }

  .font:has(input:checked) {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .font:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .sample {
    font-size: 30px;
    line-height: 1.1;
  }

  .font[data-font="rounded"] .sample {
    font-family: "Nunito Variable", sans-serif;
    font-weight: 900;
  }

  .font[data-font="pixel"] .sample {
    font-family: "Pixelify Sans Variable", sans-serif;
    font-weight: 650;
  }

  .font[data-font="system"] .sample {
    font-family: "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
    font-weight: 600;
  }

  .font-name {
    color: var(--text-2);
    font-size: 13px;
    font-weight: 700;
  }

  .select {
    flex: none;
    width: 200px;
  }

  .switch-row {
    cursor: pointer;
  }

  /* Let the hint wrap first so long translations don't push the buttons
     onto a second line when they still fit on one. */
  .buttons {
    display: flex;
    flex: none;
    gap: 8px;
    justify-content: flex-end;
  }

  .button {
    flex: none;
    height: 34px;
    padding: 0 16px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--field);
    font-weight: 600;
  }

  .button:hover {
    background: var(--surface-hover);
  }

  .button.primary {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-text);
  }

  @container (max-width: 825px) {
    .row.presets {
      grid-template-columns: minmax(0, 1fr);
    }

    .row,
    .row.column {
      gap: 10px;
      padding: 11px 16px;
    }

    .choice {
      flex: 1 1 100%;
      justify-content: space-between;
    }
  }

  @container (max-width: 650px) {
    .heading :global(.segmented label) {
      padding-inline: 10px;
    }

    .row:has(.buttons) {
      flex-direction: column;
      align-items: flex-start;
    }

    .buttons {
      flex-wrap: wrap;
      justify-content: flex-start;
    }
  }
</style>
