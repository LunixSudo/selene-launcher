<script lang="ts">
  import { untrack } from "svelte";
  import type { Instance } from "#lib/api.ts";
  import { coverOf } from "#lib/appearance.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { hasFlag, JAVA_FLAGS } from "#lib/java-args.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { filesBusy } from "#lib/state/instances.svelte.ts";
  import {
    gigabytes,
    matchingFlags,
    preferencesFor,
  } from "#lib/state/launch-preferences.svelte.ts";
  import {
    INSTANCE_BACKDROPS,
    type InstanceBackdrop,
    instanceBackdrop,
    settings,
  } from "#lib/state/settings.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import BackdropPicker from "./BackdropPicker.svelte";
  import ChangeVersionDialog from "./ChangeVersionDialog.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";

  let { instance }: { instance: Instance } = $props();

  function setBackdrop(backdrop: InstanceBackdrop) {
    if (backdrop === "app") {
      delete settings.instanceBackdrops[instance.id];
    } else {
      settings.instanceBackdrops = { ...settings.instanceBackdrops, [instance.id]: backdrop };
    }
  }

  const STEP_MB = 512;
  const MIN_MB = 1024;

  let changingVersion = $state(false);
  const launch = untrack(() => preferencesFor(instance));
  let flagQuery = $state("");
  const shownFlags = $derived(matchingFlags(flagQuery));
  const info = $derived(launch.info);
  const manual = $derived(launch.manual);
  const memoryKey = $derived(`${instance.version}|${instance.loader?.version ?? ""}`);

  $effect(() => {
    void memoryKey;
    void launch.loadMemory();
  });
</script>

<div class="options">
  <div class="launch">
    <section class="group">
      <h2>{t("changeVersion.current")}</h2>
      <div class="row">
        <span>
          {instance.version}
          {#if instance.loader}
            <span class="hint reveal"
              >· {LOADER_NAMES[instance.loader.loader]} {instance.loader.version}</span
            >
          {/if}
        </span>
        <button
          type="button"
          class="pill-button"
          disabled={filesBusy(instance.id)}
          onclick={() => (changingVersion = true)}
        >
          {t("changeVersion.change")}
        </button>
      </div>
    </section>

    <section class="group">
      <h2>{t("launchOptions.javaTitle")}</h2>

      <div class="row">
        <div class="java">
          <span>{t("launchOptions.java")}</span>
          <span
            class="hint path"
            {@attach overflowTooltip(launch.javaPath ?? t("launchOptions.javaAuto"))}
            >{launch.javaPath ?? t("launchOptions.javaAuto")}</span
          >
        </div>
        {#if launch.javaPath}
          <button type="button" class="pill-button" onclick={() => launch.setPath(null)}>
            {t("launchOptions.javaReset")}
          </button>
        {/if}
        <button type="button" class="pill-button" onclick={launch.chooseJava}>
          {t("launchOptions.chooseJava")}
        </button>
      </div>

      {#if launch.memoryError}
        <div class="row error" role="alert">
          {launch.memoryError}
          <button type="button" class="pill-button" onclick={launch.retryMemory}>
            {t("account.retry")}
          </button>
        </div>
      {/if}
      {#if info}
        {const recommended = $derived(info.recommended)}
        <label class="row reveal">
          <span>{t("instance.memoryAuto")}</span>
          <input
            class="switch"
            type="checkbox"
            checked={manual === null}
            disabled={launch.savingMemory}
            onchange={(event) =>
              launch.saveMemory(event.currentTarget.checked ? null : recommended)}
          >
        </label>

        {#if manual === null}
          <p class="hint reveal">
            {t("instance.memoryAutoHint", {
              amount: gigabytes(info.recommended),
              total: gigabytes(info.total),
            })}
          </p>
        {:else}
          <div class="slider reveal">
            <input
              type="range"
              class="range"
              style:--fraction={(manual - MIN_MB) / Math.max(1, info.max - MIN_MB)}
              min={MIN_MB}
              max={info.max}
              step={STEP_MB}
              value={manual}
              aria-label={t("instance.memory")}
              disabled={launch.savingMemory}
              oninput={(event) => (launch.manual = event.currentTarget.valueAsNumber)}
              onchange={(event) => launch.saveMemory(event.currentTarget.valueAsNumber)}
            >
            <output>{gigabytes(manual)}</output>
          </div>
          <p class="hint reveal">{t("instance.memoryManualHint")}</p>
        {/if}
      {/if}

      <label class="row">
        <span>{t("launchOptions.autoArgs")}</span>
        <input
          class="switch"
          type="checkbox"
          checked={launch.autoJavaArgs}
          onchange={(event) => {
            launch.autoJavaArgs = event.currentTarget.checked;
            void launch.save();
          }}
        >
      </label>

      {#if launch.autoJavaArgs}
        <p class="hint reveal">{t("launchOptions.autoArgsHint")}</p>
      {:else}
        <label class="form-field reveal">
          <span>{t("launchOptions.javaArgs")}</span>
          <input
            bind:value={launch.javaArgs}
            spellcheck="false"
            placeholder="-XX:+UseZGC"
            onchange={launch.save}
          >
        </label>
        <p class="hint reveal">{t("launchOptions.javaArgsHint")}</p>
        <input
          class="search"
          type="search"
          bind:value={flagQuery}
          spellcheck="false"
          placeholder={t("launchOptions.flagSearch")}
          aria-label={t("launchOptions.flagSearch")}
        >
        <div class="flags">
          {#each shownFlags as flag (flag)}
            <label class="flag">
              <input
                type="checkbox"
                checked={hasFlag(launch.javaArgs, flag)}
                onchange={(event) =>
                  launch.setFlag(flag, event.currentTarget.checked, event.currentTarget)}
              >
              <span>
                {t(`launchOptions.flags.${flag}`)}
                <span class="hint reveal">{t(`launchOptions.flagHints.${flag}`)}</span>
                <code>{JAVA_FLAGS[flag].join(" ")}</code>
              </span>
            </label>
          {:else}
            <p class="hint reveal">{t("launchOptions.flagsEmpty")}</p>
          {/each}
        </div>
      {/if}

      {#if launch.error}
        <div class="row error" role="alert">
          {launch.error}
          <button type="button" class="pill-button" onclick={launch.retry}>
            {t("account.retry")}
          </button>
        </div>
      {/if}
    </section>
  </div>
  <section class="group">
    <h2>{t("instance.backdrop")}</h2>
    <p class="hint reveal">{t("instance.backdropHint")}</p>
    <BackdropPicker
      bind:value={() => instanceBackdrop(instance.id), setBackdrop}
      options={INSTANCE_BACKDROPS}
      name="instance-backdrop"
      label={t("instance.backdrop")}
      cover={coverOf(instance.id, instance.cover)}
    />
  </section>
</div>

<ChangeVersionDialog {instance} bind:open={changingVersion} />

<ConfirmDialog
  bind:open={launch.confirmingSwitch}
  title={t("launchOptions.collectorTitle")}
  message={launch.switchingTo === "zgc"
    ? t("launchOptions.collectorZgc")
    : t("launchOptions.collectorG1")}
  confirmLabel={t("launchOptions.collectorConfirm")}
  onconfirm={launch.switchCollector}
/>

<style>
  .options {
    display: grid;
    gap: 16px;
    align-items: start;
    grid-template-columns: minmax(0, 1fr);
  }

  @container (width >= 860px) {
    .options {
      grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
    }
  }

  .launch {
    min-width: 0;
  }

  .group {
    display: grid;
    gap: 14px;
    min-width: 0;
    grid-template-columns: minmax(0, 1fr);
    padding: 18px 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--panel-bg);
  }

  .group + .group {
    margin-top: 12px;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 15px;
    font-weight: var(--display-weight);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.45;
  }

  .form-field {
    flex: 1;
  }

  .slider {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .slider input {
    flex: 1;
  }

  output {
    min-width: 56px;
    font-weight: 600;
    text-align: right;
  }

  .flags {
    display: grid;
    gap: 2px;
    max-height: 280px;
    padding: 4px 10px 4px 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .search {
    width: 100%;
    height: 36px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }

  .flag code {
    color: var(--text-muted);
    font-size: 11px;
    word-break: break-all;
  }

  .flag {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 7px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .flag:hover,
  .flag:focus-within {
    background: var(--field);
  }

  .flag input {
    margin-top: 3px;
    accent-color: var(--accent);
  }

  .flag > span {
    display: grid;
  }

  .java {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    margin: 0;
    color: var(--danger-text);
  }
</style>
