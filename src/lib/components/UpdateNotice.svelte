<script lang="ts">
  import { slide } from "svelte/transition";
  import type { Instance } from "#lib/api.ts";
  import { describeError } from "#lib/errors.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import type { InstalledContent } from "#lib/state/installed-content.svelte.ts";
  import { InstanceUpdates } from "#lib/state/instance-updates.svelte.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";

  let {
    instance,
    list,
    disabled,
    recheck,
    checking = $bindable(false),
    onupdated,
  }: {
    instance: Instance;
    list: InstalledContent | null;
    disabled: boolean;
    /** Bumped by the refresh button: checks again and shows the notice even if dismissed. */
    recheck: number;
    checking?: boolean;
    onupdated: () => void;
  } = $props();

  const updates = new InstanceUpdates();
  const ready = $derived(
    !list?.readFailed && (!library.updatingPacks.has(instance.id) || updates.working),
  );
  const reveal = $derived({ duration: motionEnabled() ? 220 : 0 });
  updates.watch(
    () => (ready ? instance : null),
    () => recheck,
    () => list,
  );
  const packError = $derived(library.packErrors.get(instance.id));
  const incomplete = $derived(
    instance.pack?.installing &&
      !library.tasks.has(instance.id) &&
      !library.updatingPacks.has(instance.id),
  );
  $effect(() => {
    checking = updates.checking || updates.working;
  });
</script>

{#if incomplete}
  <div class="notice" role="alert" transition:slide={reveal}>
    <div class="text">
      <strong>{t("errors.packIncomplete")}</strong>
      {#if packError}
        <p class="error">{describeError(packError)}</p>
      {/if}
    </div>
  </div>
{:else if ready && !instance.pack?.installing && updates.visible(instance.id, recheck > 0)}
  <div class="notice" role="status" transition:slide={reveal}>
    <span class="mark" aria-hidden="true">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 19V6M6.5 11.5 12 6l5.5 5.5" /></svg>
    </span>
    <div class="text">
      {#if updates.found}
        <strong>{t("updates.title")}</strong>
      {:else if !updates.checkFailed && !updates.error}
        <strong>{t("updates.none")}</strong>
      {/if}
      {#if instance.pack && updates.packTarget}
        <label class="toggle version">
          <input
            type="checkbox"
            disabled={updates.working || disabled}
            bind:checked={
              () => !updates.skipped.pack,
              (checked) => (updates.skipped.pack = !checked)
            }
          >
          <span>
            {t("updates.pack", { from: instance.pack.versionName, to: updates.packTarget.name })}
          </span>
        </label>
      {/if}
      {#if updates.changingPack}
        <p>{t("modpacks.updateHint")}</p>
      {:else}
        {#if instance.loader && updates.loaderTarget}
          <label class="toggle version">
            <input
              type="checkbox"
              disabled={updates.working || disabled}
              bind:checked={
                () => !updates.skipped.loader,
                (checked) => (updates.skipped.loader = !checked)
              }
            >
            <span>
              {t("updates.loader", {
                loader: LOADER_NAMES[instance.loader.loader],
                from: instance.loader.version,
                to: updates.loaderTarget,
              })}
            </span>
          </label>
        {/if}
        {#each updates.pending as kind (kind)}
          <label class="toggle">
            <input
              type="checkbox"
              disabled={updates.working || disabled}
              bind:checked={
                () => !updates.skipped[kind],
                (checked) => (updates.skipped[kind] = !checked)
              }
            >
            <span>{t(`updates.kinds.${kind}`, { count: updates.counts[kind] ?? 0 })}</span>
          </label>
        {/each}
      {/if}
      {#if updates.checkFailed}
        <p class="error" role="alert">{t("updates.checkFailed")}</p>
      {/if}
      {#if updates.error}
        <p class="error" role="alert">{updates.error}</p>
      {/if}
    </div>
    <div class="actions">
      {#if updates.checkFailed}
        <button
          type="button"
          class="pill-button"
          disabled={updates.working}
          onclick={() => updates.check(instance)}
        >
          {t("account.retry")}
        </button>
      {/if}
      {#if updates.found}
        <button
          type="button"
          class="pill-button primary"
          disabled={disabled || updates.working || !updates.chosen}
          onclick={() => updates.apply(instance, onupdated)}
        >
          {updates.working ? t("updates.working") : t("updates.update")}
        </button>
      {/if}
      <button
        type="button"
        class="pill-button"
        disabled={updates.working}
        onclick={() => updates.dismiss(instance.id)}
      >
        {updates.found ? t("updates.later") : t("account.dismiss")}
      </button>
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
    margin-bottom: var(--instance-gap);
    padding: 14px 16px 14px 14px;
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--accent) 12%, var(--surface));
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px color-mix(in srgb, var(--accent) 40%, transparent);
    backdrop-filter: var(--glass);
  }

  .mark {
    display: grid;
    flex: none;
    align-self: flex-start;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 12px;
    background: var(--accent);
    color: var(--accent-text);
  }

  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .text {
    display: grid;
    flex: 1 1 240px;
    gap: 6px;
    min-width: 0;
  }

  strong {
    font-size: 15px;
    font-weight: 800;
  }

  p {
    margin: 0;
    font-size: 13px;
  }

  .error {
    color: var(--danger-text);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  @container instance (width < 760px) {
    .notice {
      padding: 10px 12px;
      gap: 12px;
    }

    .text {
      display: flex;
      flex-wrap: wrap;
      gap: 5px 12px;
    }

    .text :is(strong, p, .version) {
      flex-basis: 100%;
    }

    .actions:has(> button:nth-child(3)) {
      display: grid;
      gap: 5px;
    }
  }
</style>
