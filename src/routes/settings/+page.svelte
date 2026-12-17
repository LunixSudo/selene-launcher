<script lang="ts" module>
  const SECTIONS = ["appearance", "game", "downloads", "general"] as const;
  type Section = (typeof SECTIONS)[number];
  /** The tab stays put when the player steps away and comes back. */
  let lastSection: Section = "appearance";
</script>

<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, type GameWindow, type LauncherConfig } from "#lib/api.ts";
  import BackdropPicker from "#lib/components/BackdropPicker.svelte";
  import BackLink from "#lib/components/BackLink.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import ReportDialog from "#lib/components/ReportDialog.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import Select from "#lib/components/Select.svelte";
  import StylePresets from "#lib/components/StylePresets.svelte";
  import { describeError } from "#lib/errors.ts";
  import { CHECKED_LOCALES, LANGUAGES, locale, setLocale, t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { backdropPreview } from "#lib/state/backdrop-preview.svelte.ts";
  import {
    ACCENTS,
    type Accent,
    AFTER_LAUNCH,
    BACKDROPS,
    FONTS,
    replaceSettings,
    STYLES,
    settings,
    THEMES,
  } from "#lib/state/settings.svelte.ts";
  import { checkForUpdate, installUpdate, launcherUpdate } from "#lib/state/update.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  const REPOSITORY_URL = "https://github.com/LunixSudo/selene-launcher/blob/main";
  const PARALLEL = ["auto", "2", "4", "8", "16"];
  const SPEEDS_MB = ["unlimited", "1", "2", "5", "10", "25"];

  let language = $state(locale());
  let version = $state("");
  let config = $state<LauncherConfig | null>(null);
  let saveError = $state<string | null>(null);
  let canUninstall = $state(false);
  let confirmingUninstall = $state(false);
  let reporting = $state(false);
  let section = $state<Section>(lastSection);

  $effect(() => {
    lastSection = section;
  });

  const sections = $derived(
    SECTIONS.map((value) => ({ value, label: t(`settings.sections.${value}`) })),
  );

  const DEFAULT_SIZE = { width: 1280, height: 720 };

  function setGameWindow(window: GameWindow) {
    saveConfig({ gameWindow: window });
  }

  function resize(window: GameWindow, side: "width" | "height", value: number) {
    if (window.mode === "custom" && Number.isFinite(value) && value >= 200) {
      setGameWindow({ ...window, [side]: Math.round(value) });
    }
  }

  const parallelOptions = $derived(
    PARALLEL.map((value) => ({
      value,
      label: value === "auto" ? t("settings.auto") : value,
    })),
  );
  /** Languages the game ships, by its own codes. */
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
      const [language, region] = code.split("_");
      const tag = `${language}-${region.toUpperCase()}`;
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

  $effect(() => {
    api
      .config()
      .then((loaded) => {
        config = loaded;
      })
      .catch(() => {});
  });

  function saveConfig(changes: Partial<LauncherConfig>) {
    if (!config) {
      return;
    }
    config = { ...config, ...changes };
    api
      .setConfig(config)
      .then(() => (saveError = null))
      .catch((err) => (saveError = describeError(err)));
  }

  const SETTINGS_FILE_FILTER = { name: "Selene Launcher", extensions: ["json"] };

  async function exportSettings() {
    const path = await save({
      defaultPath: "selene-launcher-settings.json",
      filters: [SETTINGS_FILE_FILTER],
    });
    if (path) {
      await api
        .exportSettings(path, $state.snapshot(settings))
        .then(() => (saveError = null))
        .catch((err) => (saveError = describeError(err)));
    }
  }

  async function importSettings() {
    const path = await open({ filters: [SETTINGS_FILE_FILTER] });
    if (!path) {
      return;
    }
    try {
      const imported = await api.importSettings(path);
      replaceSettings(imported.interface);
      config = imported.launcher;
      saveError = null;
    } catch (err) {
      saveError = describeError(err);
    }
  }

  const themes = $derived(THEMES.map((value) => ({ value, label: t(`settings.themes.${value}`) })));
  const afterLaunch = $derived(
    AFTER_LAUNCH.map((value) => ({ value, label: t(`settings.afterLaunchOptions.${value}`) })),
  );

  $effect(() => {
    if (language !== locale()) {
      setLocale(language);
    }
  });

  $effect(() => {
    api
      .canUninstall()
      .then((available) => {
        canUninstall = available;
      })
      .catch(() => {});
  });

  $effect(() => {
    getVersion()
      .then((current) => {
        version = current;
      })
      .catch(() => {});
  });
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

  {#if saveError}
    <p class="save-error" role="alert">{saveError}</p>
  {/if}

  <div class="content" {@attach scrollFade}>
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
          {@const window = config.gameWindow}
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
                setGameWindow(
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
                setGameWindow(
                  event.currentTarget.checked
                    ? { mode: "custom", ...DEFAULT_SIZE }
                    : { mode: "standard" },
                )}
            >
          </label>
          {#if window.mode === "custom"}
            <div class="row size">
              <label class="form-field">
                <span>{t("launchOptions.width")}</span>
                <input
                  type="number"
                  min="200"
                  step="1"
                  value={window.width}
                  onchange={(event) => resize(window, "width", event.currentTarget.valueAsNumber)}
                >
              </label>
              <span class="times">×</span>
              <label class="form-field">
                <span>{t("launchOptions.height")}</span>
                <input
                  type="number"
                  min="200"
                  step="1"
                  value={window.height}
                  onchange={(event) => resize(window, "height", event.currentTarget.valueAsNumber)}
                >
              </label>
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
          <label class="row switch-row">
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
              <h3>{t("settings.autoUpdateMods")}</h3>
              <p>{t("settings.autoUpdateModsHint")}</p>
            </div>
            <input
              class="switch"
              type="checkbox"
              checked={config.autoUpdateMods}
              onchange={(event) => saveConfig({ autoUpdateMods: event.currentTarget.checked })}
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
              onchange={(event) => saveConfig({ autoUpdateJava: event.currentTarget.checked })}
            >
          </label>
          <label class="row switch-row">
            <div>
              <h3>{t("settings.highPerformanceGpu")}</h3>
              <p>{t("settings.highPerformanceGpuHint")}</p>
            </div>
            <input
              class="switch"
              type="checkbox"
              checked={config.highPerformanceGpu}
              onchange={(event) => saveConfig({ highPerformanceGpu: event.currentTarget.checked })}
            >
          </label>
        {/if}
        {#if config}
          {@const current = config}
          <div class="row">
            <div>
              <h3>{t("settings.gameLanguage")}</h3>
              <p>{t("settings.gameLanguageHint")}</p>
            </div>
            <div class="select">
              <Select
                bind:value={
                  () => current.gameLanguage ?? "system",
                  (value) => saveConfig({ gameLanguage: value === "system" ? null : value })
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
          <button type="button" class="button" onclick={() => api.openDataFolder()}>
            {t("instances.openFolder")}
          </button>
        </div>
        <div class="row">
          <div>
            <h3>{t("settings.transfer")}</h3>
            <p>{t("settings.transferHint")}</p>
          </div>
          <div class="buttons">
            <button type="button" class="button" onclick={exportSettings}>
              {t("settings.exportSettings")}
            </button>
            <button type="button" class="button" onclick={importSettings}>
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
            <button type="button" class="button" onclick={() => api.openLogsFolder()}>
              {t("settings.openLogs")}
            </button>
            <button type="button" class="button" onclick={() => (reporting = true)}>
              {t("settings.report")}
            </button>
          </div>
        </div>
      </section>
    {/if}

    {#if section === "downloads"}
      {#if config}
        {@const current = config}
        <section class="panel">
          <h2 class="panel-title">{t("settings.downloads")}</h2>
          <div class="row">
            <div>
              <h3>{t("settings.maxDownloads")}</h3>
              <p>{t("settings.maxDownloadsHint")}</p>
            </div>
            <div class="select">
              <Select
                bind:value={
                  () => String(current.maxDownloads ?? "auto"),
                  (value) => saveConfig({ maxDownloads: value === "auto" ? null : Number(value) })
                }
                options={parallelOptions}
              />
            </div>
          </div>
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
    saveConfig({
      speedLimitKib: value === "unlimited" ? null : Number(value) * 1024,
    })
                }
                options={speedOptions}
              />
            </div>
          </div>
        </section>
      {/if}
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
        <div class="row">
          <div>
            <h3>{t("settings.language")}</h3>
            {#if !CHECKED_LOCALES.includes(language)}
              <p>{t("settings.machineTranslation")}</p>
            {/if}
          </div>
          <div class="select">
            <Select bind:value={language} options={LANGUAGES} />
          </div>
        </div>
      </section>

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
            <h3>Selene Launcher {version}</h3>
            {#if launcherUpdate.error}
              <p class="error">{launcherUpdate.error}</p>
            {:else if launcherUpdate.checked && !launcherUpdate.available}
              <p>{t("update.upToDate")}</p>
            {/if}
          </div>
          {#if launcherUpdate.available}
            <button
              type="button"
              class="button primary"
              disabled={launcherUpdate.installing}
              onclick={installUpdate}
            >
              {launcherUpdate.installing
                ? t("update.installing")
                : t("update.available", { version: launcherUpdate.available.version })}
            </button>
          {:else}
            <button
              type="button"
              class="button"
              disabled={launcherUpdate.checking}
              onclick={checkForUpdate}
            >
              {launcherUpdate.checking ? t("update.checking") : t("update.checkNow")}
            </button>
          {/if}
        </div>
      </section>

      {#if canUninstall}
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
            openUrl(`${REPOSITORY_URL}/${locale() === "ru" ? "PRIVACY.ru.md" : "PRIVACY.md"}`)}
        >
          {t("settings.privacy")}
        </button>
        ·
        <a class="link" href="/licenses">{t("licenses.title")}</a>
      </p>
    {/if}
  </div>
</section>

<ReportDialog bind:open={reporting} />

<ConfirmDialog
  bind:open={confirmingUninstall}
  title={t("settings.uninstallTitle")}
  message={t("settings.uninstallMessage")}
  confirmLabel={t("settings.uninstallButton")}
  onconfirm={() => api.uninstallLauncher()}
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

  .content > .panel {
    transition: opacity 210ms var(--ease);
  }

  @starting-style {
    .content > .panel {
      opacity: 0.4;
    }
  }

  .row.size {
    justify-content: flex-start;
    align-items: end;
    gap: 10px;
  }

  .size .form-field {
    width: 120px;
  }

  /* A number field is wider than its label by default and would run into the next one. */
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
    color: var(--accent);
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
    color: var(--danger);
  }

  .save-error {
    margin: 0;
    color: var(--danger);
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

  /* The same landscape behind all three windows makes the opacity easy to compare. */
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

  /* The hint wraps first: a long one in some languages would otherwise push the buttons
     onto two lines while there is room for them. */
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
