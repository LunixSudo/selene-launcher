<script lang="ts">
  import { onMount } from "svelte";
  import { innerHeight, innerWidth } from "svelte/reactivity/window";
  import BackLink from "#lib/components/BackLink.svelte";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import PlayerHead from "#lib/components/PlayerHead.svelte";
  import QuickFilter from "#lib/components/QuickFilter.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import SkinViewer from "#lib/components/SkinViewer.svelte";
  import TextureCrop from "#lib/components/TextureCrop.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { UI_ICONS } from "#lib/icons.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { preloadSkinViewer } from "#lib/skin-texture.ts";
  import { DeferredRows } from "#lib/state/deferred-rows.svelte.ts";
  import { motionEnabled, SKIN_ANIMATIONS, settings } from "#lib/state/settings.svelte.ts";
  import { Skins } from "#lib/state/skins.svelte.ts";
  import { overflowTooltip, tooltip } from "#lib/tooltip.ts";
  import { snapshot } from "$app/navigation";

  const animationIcons = {
    idle: "M10 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM6 14l2-5h8l2 5M10 10v5l-1 6m5-11v5l1 6M10 15h4",
    walk: "M12 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 13l3-3 5-1 3 4h3m-6-4-2 6 4 2 1 4M10 18l-3 3",
    run: "M14 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 10l4-3 5 2-4 6 5 1-1 5m1-10 2 2 4-2M9 17l-3 2-4-2",
    fly: "M10 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM10 11 2 5l1 7 6 4 1-5h4l1 5 6-4 1-7-8 6m-3 4-1 5m3-5 1 5",
    wave: "M9 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 15l2-5h9l3-6M9 11v5l-1 5m5-10v5l1 5M9 16h4",
  };

  const skins = new Skins();
  const tiles = new DeferredRows(".content", ".skins li", 320);
  const firstScreen = $derived(
    Math.ceil((innerWidth.current ?? 900) / 190) * Math.ceil((innerHeight.current ?? 580) / 106),
  );
  let query = $state("");
  let position = $state.raw({ top: 0 });
  snapshot({
    id: "skin-library",
    capture: () => ({ query, position }),
    restore: (view) => {
      query = view.query;
      position = view.position;
    },
  });
  let confirming = $state(false);
  let action = $state.raw<{
    title: string;
    message: string;
    label: string;
    confirm: () => Promise<string | undefined>;
  }>();
  const matches = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return term
      ? skins.library.filter((skin) => skin.name.toLowerCase().includes(term))
      : skins.library;
  });
  const searchable = $derived(skins.library.length > 8 || !!query);

  function askRemove(id: string, name: string, keepFile: boolean) {
    action = {
      title: t("skins.remove"),
      message: t(keepFile ? "skins.forgetMessage" : "skins.removeMessage", { name }),
      label: t("skins.remove"),
      confirm: () => skins.remove(id, keepFile),
    };
    confirming = true;
  }

  function askReset() {
    if (!account) return;
    const { id, name } = account;
    action = {
      title: t("skins.reset"),
      message: t("skins.resetMessage", { name }),
      label: t("skins.resetButton"),
      confirm: () => skins.reset(id),
    };
    confirming = true;
  }
  let refresh = $state(0);

  const account = $derived(skins.account);
  const accountId = $derived(account?.id);
  const profile = $derived(skins.profile);
  const preview = $derived(skins.preview);
  const empty = $derived(skins.loaded && !skins.library.length);
  const busy = $derived(skins.busy || skins.writing);
  const shownSkin = $derived(preview?.image ?? (profile ? profile.skin?.url : account?.skin));
  const activeCape = $derived(profile?.capes.find((cape) => cape.active) ?? null);
  const waitingForProfile = $derived(!!account && !profile && !skins.profileError);
  const capeOptions = $derived([
    { id: "none", name: t("skins.noCape"), url: null, active: !!profile && !activeCape },
    ...(profile?.capes ?? []),
  ]);
  type CapeOption = (typeof capeOptions)[number];
  let hoveredCape = $state.raw<CapeOption>();
  let focusedCape = $state.raw<CapeOption>();
  const shownCape = $derived(
    (
      capeOptions.find((cape) => cape === hoveredCape) ??
      capeOptions.find((cape) => cape === focusedCape) ??
      activeCape
    )?.url ?? null,
  );
  const savedCurrent = $derived(skins.savedUrl !== null && skins.savedUrl === profile?.skin?.url);
  const animationOptions = $derived(
    SKIN_ANIMATIONS.map((value) => ({ value, label: t(`skins.animations.${value}`) })),
  );
  const variants = $derived([
    { value: "classic" as const, label: t("skins.classic") },
    { value: "slim" as const, label: t("skins.slim") },
  ]);

  onMount(() => {
    void skins.load();
  });
  $effect(() => {
    void refresh;
    return skins.watchProfile(accountId);
  });

  /** Resume page scrolling when the pointer reaches either end of the cape row. */
  function scrollCapes(event: WheelEvent & { currentTarget: HTMLElement }) {
    const row = event.currentTarget;
    if (event.ctrlKey || event.deltaX || !event.deltaY) {
      return;
    }
    const step = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? row.clientWidth : 1;
    const before = row.scrollLeft;
    row.scrollLeft += event.deltaY * step;
    if (before !== row.scrollLeft) {
      event.preventDefault();
    }
  }
</script>

<section class="page">
  <header>
    <BackLink />
    <h1 class="page-title">{t("skins.title")}</h1>
  </header>

  <div class="layout">
    <aside class="stage" {@attach scrollFade}>
      {#if shownSkin}
        <SkinViewer
          skin={shownSkin}
          variant={preview?.variant ?? profile?.skin?.variant}
          cape={shownCape}
          animation={settings.skinAnimation}
        />
      {:else}
        <div class="placeholder">
          <svg class="jersey" viewBox="0 0 40 36" shape-rendering="crispEdges" aria-hidden="true">
            <path
              fill="var(--gold)"
              d="M5 4h1v2h2v1H6v2H5V7H3V6h2zM34 22h1v2h2v1h-2v2h-1v-2h-2v-1h2z"
            />
            <path
              fill="var(--text-2)"
              d="M32 4h1v1h1v1h-1v1h-1V6h-1V5h1zM7 25h1v1H7zM29 30h1v1h-1z"
            />
            <path fill="var(--background)" d="M13 7h14v1h4v2h3v10h-6v10H12V20H6V10h3V8h4z" />
            <path fill="var(--accent)" d="M13 8h4v2h6V8h4v1h3v2h3v8h-6v10H13V19H7v-8h3V9h3z" />
            <path
              fill="#fff"
              opacity=".38"
              d="M7 11h3V9h3V8h4v2h-4v1h-3v2H7zm16-3h4v1h3v2h-3v-1h-4zM7 16h5v2H7zm21 0h5v2h-5z"
            />
            <path
              opacity=".28"
              d="M12 14h2v5h-2zm14 0h2v5h-2zM13 27h14v2H13zm3-19h1v2h6V8h1v3h-1v1h-6v-1h-1z"
            />
            <path
              fill="var(--gold)"
              d="M19 15h1v2h-1v3h1v1h4v1h-1v1h-5v-1h-1v-1h-1v-4h1v-1h2zm4 0h1v1h1v1h-1v1h-1v-1h-1v-1h1z"
            />
          </svg>
          {#if account}
            <strong>{account.name}</strong>
          {/if}
          {#if empty}
            <p class="caption">{t("skins.empty")}</p>
          {/if}
        </div>
      {/if}
      {#if shownSkin}
        <fieldset class="animations reveal">
          <legend class="sr-only">{t("skins.animation")}</legend>
          {#each animationOptions as option (option.value)}
            <label {@attach overflowTooltip(option.label, "span")}>
              <input
                type="radio"
                name="skin-animation"
                value={option.value}
                aria-label={option.label}
                bind:group={settings.skinAnimation}
              >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d={animationIcons[option.value]} />
              </svg>
              <span>{option.label}</span>
            </label>
          {/each}
        </fieldset>
      {/if}
      {#if preview}
        <p class="caption preview-name reveal" {@attach overflowTooltip(preview.name)}>
          {t("skins.previewing", { name: preview.name })}
        </p>
        <fieldset class="variant" disabled={busy}>
          <Segmented
            bind:value={() => preview.variant, (variant) => skins.setVariant(preview.id, variant)}
            options={variants}
            name="variant"
            label={t("skins.arms")}
          />
        </fieldset>
        <div class="actions">
          <button type="button" class="pill-button" onclick={() => (skins.selected = null)}>
            {t("skins.back")}
          </button>
          <button
            type="button"
            class="pill-button primary"
            disabled={busy || !profile || !preview.image}
            onclick={() => skins.apply(preview.id)}
          >
            {skins.busy ? t("skins.applying") : t("skins.apply")}
          </button>
        </div>
      {:else if account && shownSkin}
        <p class="caption">{t("skins.current", { name: profile?.name ?? account.name })}</p>
        <button
          type="button"
          class="pill-button"
          disabled={!profile?.skin || !skins.canWrite || savedCurrent}
          onclick={() => skins.saveCurrent()}
        >
          {savedCurrent
            ? t("skins.saved")
            : skins.saving
              ? t("skins.saving")
              : t("skins.saveCurrent")}
        </button>
      {/if}
      {#if account}
        <fieldset class="capes" aria-busy={waitingForProfile} onwheel={scrollCapes}>
          <legend class="sr-only">{t("skins.cape")}</legend>
          {#each capeOptions as cape (cape.id)}
            <button
              type="button"
              class={["cape", { selected: cape.active }]}
              aria-pressed={cape.active}
              disabled={busy || !profile?.capes.length}
              aria-label={cape.name}
              {@attach tooltip(cape.name)}
              onpointerenter={() => (hoveredCape = cape)}
              onpointerleave={() => (hoveredCape = undefined)}
              onfocus={(event) => {
                if (!event.currentTarget.matches(":focus-visible")) return;
                focusedCape = cape;
                event.currentTarget.scrollIntoView({
                  block: "nearest",
                  inline: "nearest",
                  behavior: motionEnabled() ? "smooth" : "instant",
                });
              }}
              onblur={() => (focusedCape = undefined)}
              onclick={() => skins.setCape(cape.id)}
            >
              <span class={["cape-art", { none: !cape.url }]} aria-hidden="true">
                {#if cape.url}
                  <TextureCrop src={cape.url} x={1} y={1} width={10} height={16} reveal />
                {:else}
                  <svg viewBox="0 0 20 20" aria-hidden="true">
                    <circle cx="10" cy="10" r="7" />
                    <path d="M5 5l10 10" />
                  </svg>
                {/if}
              </span>
            </button>
          {/each}
          {#if waitingForProfile}
            <span class="cape loading-cape" aria-hidden="true"><span class="cape-art"></span></span>
          {/if}
          {#if !profile?.capes.length}
            <span class="caption" role="status">
              {waitingForProfile
                ? t("instance.loadingMore")
                : profile
                  ? t("skins.noCape")
                  : t("skins.cape")}
            </span>
          {/if}
        </fieldset>
      {/if}
    </aside>

    <div class="content" {@attach (node) => scrollFade(node, position)}>
      {#if !account}
        <p class="notice">{t("skins.signIn")}</p>
      {:else if skins.profileError}
        <div class="notice error row" role="alert">
          <span>{skins.profileError}</span>
          <button type="button" class="pill-button" onclick={() => refresh++}>
            {t("account.retry")}
          </button>
        </div>
      {/if}
      {#if skins.actionError && !confirming}
        <p class="notice error" role="alert">{skins.actionError}</p>
      {/if}

      <section class="panel">
        <div class="panel-header">
          <div>
            <h2>{t("skins.library")}</h2>
            {#if empty}
              <p>{t("skins.libraryHint")}</p>
            {/if}
          </div>
          {#if searchable}
            <QuickFilter bind:query label={t("skins.library")} />
          {/if}
          <button
            type="button"
            class="pill-button primary add"
            disabled={!skins.canWrite}
            onclick={async () => {
              if (await skins.add()) query = "";
            }}
          >
            <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12M10 4v12" /></svg>
            {t("skins.add")}
          </button>
        </div>
        {#if skins.loadError}
          <div class="notice error row" role="alert">
            <span>{skins.loadError}</span>
            <button type="button" class="pill-button" onclick={() => skins.load()}>
              {t("account.retry")}
            </button>
          </div>
        {:else if !skins.loaded}
          <p role="status">{t("instance.loadingMore")}</p>
        {:else if matches.length}
          <ul class="skins reveal-rows" onfocusin={tiles.prepareNeighbours}>
            {#each matches as skin, index (skin.id)}
              {const deferred = $derived(
                index < firstScreen || index === matches.length - 1 ? null : tiles.defer(),
              )}
              {#if deferred && !deferred.ready}
                <li class="pending" aria-hidden="true" {@attach deferred.observe}></li>
              {:else}
                {const missing = $derived(skin.image === null)}
                <li
                  class={["tile", { selected: skin.id === skins.selected, missing }]}
                  {@attach skin.mount}
                >
                  <button
                    type="button"
                    class="pick"
                    aria-pressed={skin.id === skins.selected}
                    aria-busy={skin.image === undefined}
                    disabled={!skin.image}
                    {@attach missing
                      ? tooltip(t("skins.textureError"))
                      : overflowTooltip(skin.name)}
                    onpointerenter={shownSkin ? undefined : preloadSkinViewer}
                    onfocus={shownSkin ? undefined : preloadSkinViewer}
                    onclick={() => (skins.selected = skin.id)}
                  >
                    {#if missing}
                      <span class="unavailable">
                        <svg viewBox="0 0 24 24" aria-hidden="true">
                          <path d="M12 8v5m0 3h.01M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0" />
                        </svg>
                        <span class="sr-only">{t("skins.textureError")}</span>
                      </span>
                    {:else}
                      <PlayerHead skin={skin.image ?? null} name={skin.name} size={44} />
                    {/if}
                    <span class="tile-name">{skin.name}</span>
                  </button>
                  <button
                    type="button"
                    class="icon-button danger remove"
                    aria-haspopup="dialog"
                    aria-label={`${t("skins.remove")} · ${skin.name}`}
                    {@attach tooltip(t("skins.remove"))}
                    disabled={!skins.canWrite || skin.image === undefined}
                    onclick={() => askRemove(skin.id, skin.name, missing)}
                  >
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d={UI_ICONS.delete} /></svg>
                  </button>
                </li>
              {/if}
            {/each}
          </ul>
        {:else if !empty}
          <p role="status">{t("instance.nothingFound")}</p>
        {/if}
      </section>

      {#if account}
        <section class="panel">
          <div class="row">
            <div>
              <h3>{t("skins.reset")}</h3>
              <p>{t("skins.resetHint")}</p>
            </div>
            <button
              type="button"
              class="pill-button"
              disabled={busy || !profile?.skin}
              aria-haspopup="dialog"
              onclick={askReset}
            >
              {t("skins.resetButton")}
            </button>
          </div>
        </section>
      {/if}
    </div>
  </div>
</section>

{#if action}
  <ConfirmDialog
    bind:open={confirming}
    title={action.title}
    message={action.message}
    confirmLabel={action.label}
    onconfirm={action.confirm}
  />
{/if}

<style>
  .page {
    container-type: inline-size;
  }

  header {
    display: grid;
    gap: 4px;
    padding-top: 8px;
  }

  .layout {
    display: grid;
    flex: 1;
    grid-template-columns: clamp(244px, min(46cqi, 60vh), 510px) minmax(0, 1fr);
    gap: clamp(12px, 2cqi, 20px);
    min-height: 0;
  }

  .stage {
    display: grid;
    container-type: inline-size;
    grid-template-columns: minmax(0, 1fr);
    grid-auto-rows: max-content;
    align-content: start;
    justify-items: center;
    gap: clamp(7px, 1.3vh, 10px);
    min-height: 0;
    padding: clamp(10px, 1.5cqi, 16px);
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background:
      radial-gradient(
        circle at 50% 35%,
        color-mix(in srgb, var(--accent) 22%, transparent),
        transparent 70%
      ),
      var(--surface);
    backdrop-filter: var(--glass);
  }

  .stage:has(:global(.viewer-slot), .placeholder) {
    grid-template-rows: minmax(112px, 1fr);
  }

  .placeholder {
    display: grid;
    align-content: center;
    justify-items: center;
    gap: 5px;
    max-width: 90%;
    text-align: center;
    overflow-wrap: anywhere;
  }

  .placeholder strong,
  h2 {
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: var(--display-weight);
  }

  .jersey {
    width: min(60cqi, 28vh, 200px);
    margin-bottom: 6px;
  }

  .caption {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    text-align: center;
    overflow-wrap: anywhere;
  }

  .preview-name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }

  .content {
    display: grid;
    container-type: inline-size;
    grid-template-columns: minmax(0, 1fr);
    grid-auto-rows: max-content;
    align-content: start;
    gap: 16px;
    min-height: 0;
    overflow-y: auto;
  }

  .notice {
    margin: 0;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface);
    font-size: 13px;
  }

  .variant {
    min-width: 0;
    max-width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .notice.error {
    color: var(--danger-text);
  }

  .panel {
    gap: 16px;
    padding: 18px;
  }

  .panel-header,
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .panel-header {
    flex-wrap: wrap;
  }

  h2,
  h3 {
    margin: 0;
  }

  h3 {
    font-size: 15px;
    font-weight: 800;
  }

  .panel p {
    margin: 4px 0 0;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.4;
  }

  .add {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }

  .add svg,
  .animations svg,
  .cape svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 1.8;
  }

  .skins {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
    grid-auto-rows: 96px;
    margin: 0;
    padding: 0;
    list-style: none;
    gap: 10px;
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: none;
  }

  .animations {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 3px;
    width: 100%;
    min-width: 0;
    padding: 4px;
    border-radius: var(--radius-md);
    background: var(--field);
  }

  .animations input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .animations label {
    position: relative;
    display: grid;
    place-items: center;
    gap: 2px;
    padding: 6px 0;
    border-radius: var(--radius-sm);
    color: var(--text-2);
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    transition:
      background 150ms var(--ease),
      color 150ms var(--ease);
  }

  .animations label:hover {
    color: var(--text);
    background: var(--surface-hover);
  }

  .animations span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .animations label:has(input:checked) {
    background: var(--accent);
    color: var(--accent-text);
  }

  .animations label:has(input:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  .capes {
    display: flex;
    gap: 8px;
    width: 100%;
    /* Keep the same row height while the profile loads and when the collection scrolls. */
    height: 80px;
    min-width: 0;
    padding: 8px 4px 2px;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    border-top: 1px solid var(--border);
    scrollbar-width: thin;
  }

  .capes .caption {
    align-self: center;
    margin-bottom: 8px;
  }

  .pending {
    border-radius: var(--radius-md);
    background: var(--field);
  }

  .unavailable {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    color: var(--text-2);
  }

  .unavailable svg {
    width: 28px;
    height: 28px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }

  .tile {
    position: relative;
    min-width: 0;
  }

  .cape {
    flex: none;
    scroll-margin-inline: 4px;
    display: grid;
    place-items: center;
    width: 42px;
    height: 58px;
    padding: 0;
    border: 1.5px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--field);
    transition:
      border-color 150ms var(--ease),
      background 150ms var(--ease);
  }

  .pick {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    justify-items: center;
    gap: 8px;
    width: 100%;
    height: 100%;
    padding: 14px 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: var(--field);
    transition: border-color 150ms var(--ease);
  }

  .cape:where(:hover, :focus-visible):enabled,
  .pick:where(:enabled):is(:hover, :focus-visible) {
    border-color: var(--text-muted);
    background: var(--surface-hover);
  }

  .cape.selected,
  .selected .pick {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
    background: var(--accent-soft);
  }

  .tile-name {
    max-width: 100%;
    overflow: hidden;
    font-size: 13px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .remove {
    position: absolute;
    top: 2px;
    right: 2px;
    width: 24px;
    height: 24px;
    opacity: 0;
  }

  .missing .remove,
  .tile:hover .remove,
  .tile:focus-within .remove {
    opacity: 1;
  }

  @media (hover: none) {
    .remove {
      opacity: 1;
    }
  }

  .cape-art {
    width: 30px;
    height: 48px;
    overflow: hidden;
    border-radius: 4px;
  }

  .cape-art:not(.none) {
    background: var(--field);
  }

  .cape-art.none {
    display: grid;
    place-items: center;
    color: var(--text-2);
  }

  @container (max-width: 332px) {
    .animations span {
      display: none;
    }

    .actions .pill-button {
      padding-inline: 10px;
    }

    .variant :global(.segmented label) {
      padding-inline: 8px;
    }
  }

  @container (max-width: 446px) {
    .panel {
      padding: 14px;
    }

    .panel-header:has(p),
    .row {
      flex-direction: column;
      align-items: flex-start;
      gap: 12px;
    }
  }

  @container (max-width: 514px) {
    .layout {
      display: flex;
      flex-direction: column;
      overflow-y: auto;
    }

    .stage,
    .content {
      flex: none;
      overflow: visible;
    }

    .stage:has(:global(.viewer-slot)) {
      grid-template-rows: clamp(140px, 34vh, 240px);
    }
  }
  :global(:root[data-motion="on"]) .capes button:not(:first-of-type) {
    animation: cape-in 180ms var(--ease);
  }

  :global(:root[data-motion="on"]) .loading-cape .cape-art {
    animation: loading-cape 1100ms ease-in-out infinite alternate;
  }

  @keyframes loading-cape {
    to {
      background: var(--surface-hover);
    }
  }

  @keyframes cape-in {
    from {
      opacity: 0;
      translate: 0 3px;
    }
  }
</style>
