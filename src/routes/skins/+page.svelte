<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { inferModelType, loadImage, loadSkinToCanvas } from "skinview-utils";
  import { untrack } from "svelte";
  import {
    api,
    type CommandError,
    isCommandError,
    type SavedSkin,
    type SkinProfile,
    type SkinVariant,
  } from "#lib/api.ts";
  import BackLink from "#lib/components/BackLink.svelte";
  import PlayerHead from "#lib/components/PlayerHead.svelte";
  import Segmented from "#lib/components/Segmented.svelte";
  import SkinViewer from "#lib/components/SkinViewer.svelte";
  import TextureCrop from "#lib/components/TextureCrop.svelte";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { activeAccount, loadAccounts } from "#lib/state/accounts.svelte.ts";
  import { SKIN_ANIMATIONS, settings } from "#lib/state/settings.svelte.ts";
  import {
    currentSkinProfile,
    refreshSkinProfile,
    rememberSkinProfile,
  } from "#lib/state/skin-profile.svelte.ts";
  import { tooltip } from "#lib/tooltip.ts";

  const animationIcons = {
    idle: "M10 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM6 14l2-5h8l2 5M10 10v5l-1 6m5-11v5l1 6M10 15h4",
    walk: "M12 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 13l3-3 5-1 3 4h3m-6-4-2 6 4 2 1 4M10 18l-3 3",
    run: "M14 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 10l4-3 5 2-4 6 5 1-1 5m1-10 2 2 4-2M9 17l-3 2-4-2",
    fly: "M10 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM10 11 2 5l1 7 6 4 1-5h4l1 5 6-4 1-7-8 6m-3 4-1 5m3-5 1 5",
    wave: "M9 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM5 15l2-5h9l3-6M9 11v5l-1 5m5-10v5l1 5M9 16h4",
  };

  let profileError = $state<CommandError | null>(null);
  let library = $state<SavedSkin[]>([]);
  let selected = $state<string | null>(null);
  let busy = $state(false);
  let actionError = $state<CommandError | null>(null);
  let hoveredCape = $state<string | null>(null);
  let focusedCape = $state<string | null>(null);
  let saving = $state(false);
  let savedUrl = $state<string | null>(null);

  const account = $derived(activeAccount());
  const accountId = $derived(account?.id);
  const profile = $derived(currentSkinProfile(accountId));
  const preview = $derived(library.find((skin) => skin.id === selected));
  const shownSkin = $derived(preview?.image ?? (profile ? profile.skin?.url : account?.skin));
  const activeCape = $derived(profile?.capes.find((cape) => cape.active) ?? null);
  const capeOptions = $derived([
    { id: "none", name: t("skins.noCape"), url: null, active: !activeCape },
    ...(profile?.capes ?? []),
  ]);
  const previewCape = $derived(hoveredCape ?? focusedCape);
  const shownCape = $derived(
    (capeOptions.find((cape) => cape.id === previewCape) ?? activeCape)?.url ?? null,
  );
  const savedCurrent = $derived(savedUrl !== null && savedUrl === profile?.skin?.url);
  const animationOptions = $derived(
    SKIN_ANIMATIONS.map((value) => ({ value, label: t(`skins.animations.${value}`) })),
  );
  const variants = $derived([
    { value: "classic" as const, label: t("skins.classic") },
    { value: "slim" as const, label: t("skins.slim") },
  ]);

  $effect(() => {
    api
      .savedSkins()
      .then((skins) => {
        library = skins;
      })
      .catch(() => {});
  });

  // Keyed by id: reloading the account list after each change hands out new objects, and
  // reacting to those would ask Mojang for the profile again and again.
  $effect(() => {
    const id = accountId;
    profileError = null;
    savedUrl = null;
    hoveredCape = null;
    focusedCape = null;
    if (!id) return;
    let active = true;
    untrack(() => refreshSkinProfile(id))
      .then(() => {
        if (!active || account?.id !== id) return;
        if (
          profile &&
          (account.name !== profile.name || account.skin !== (profile.skin?.url ?? null))
        ) {
          return loadAccounts();
        }
      })
      .catch((error) => {
        if (active) profileError = asError(error);
      });
    return () => {
      active = false;
    };
  });

  function asError(error: unknown): CommandError {
    return isCommandError(error) ? error : { kind: "core", message: String(error) };
  }

  async function change(request: () => Promise<SkinProfile>) {
    busy = true;
    actionError = null;
    try {
      const changed = await request();
      if (activeAccount()?.id !== changed.id) return;
      rememberSkinProfile(changed);
      selected = null;
      await loadAccounts();
    } catch (error) {
      actionError = asError(error);
    } finally {
      busy = false;
    }
  }

  async function addSkin() {
    const path = await open({ filters: [{ name: t("skins.files"), extensions: ["png"] }] });
    if (!path) {
      return;
    }
    actionError = null;
    try {
      const added = await api.addSkin(path, "classic");
      library = [added, ...library.filter((skin) => skin.id !== added.id)];
      selected = added.id;
      if ((await guessVariant(added.image)) === "slim") {
        await setVariant(library[0], "slim");
      }
    } catch (error) {
      actionError = asError(error);
    }
  }

  /** Slim skins leave the outer pixels of the arms empty. */
  async function guessVariant(image: string): Promise<SkinVariant> {
    try {
      const canvas = document.createElement("canvas");
      loadSkinToCanvas(canvas, await loadImage(image));
      return inferModelType(canvas) === "slim" ? "slim" : "classic";
    } catch {
      return "classic";
    }
  }

  /** Let the page scroll again when the pointer reaches either end of the cape row. */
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

  async function saveCurrent() {
    saving = true;
    actionError = null;
    try {
      const saved = await api.saveCurrentSkin();
      library = [saved, ...library.filter((skin) => skin.id !== saved.id)];
      savedUrl = profile?.skin?.url ?? null;
    } catch (error) {
      actionError = asError(error);
    } finally {
      saving = false;
    }
  }

  async function setVariant(skin: SavedSkin, variant: SkinVariant) {
    skin.variant = variant;
    await api.setSkinVariant(skin.id, variant);
  }

  async function removeSkin(skin: SavedSkin) {
    await api.removeSkin(skin.id);
    library = library.filter((saved) => saved.id !== skin.id);
    if (selected === skin.id) {
      selected = null;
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
          {#if !library.length}
            <p class="caption">{t("skins.empty")}</p>
          {/if}
        </div>
      {/if}
      <fieldset class="animations">
        <legend class="sr-only">{t("skins.animation")}</legend>
        {#each animationOptions as option (option.value)}
          <label>
            <input
              type="radio"
              name="skin-animation"
              value={option.value}
              aria-label={option.label}
              bind:group={settings.skinAnimation}
              {@attach tooltip(option.label)}
            >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d={animationIcons[option.value]} />
            </svg>
            <span>{option.label}</span>
          </label>
        {/each}
      </fieldset>
      {#if preview}
        <p class="caption">{t("skins.previewing", { name: preview.name })}</p>
        <Segmented
          bind:value={() => preview.variant, (variant) => setVariant(preview, variant)}
          options={variants}
          name="variant"
          label={t("skins.arms")}
        />
        <div class="actions">
          <button type="button" class="pill-button" onclick={() => (selected = null)}>
            {t("skins.back")}
          </button>
          <button
            type="button"
            class="pill-button primary"
            disabled={busy || !profile}
            onclick={() => change(() => api.applySkin(preview.id))}
          >
            {busy ? t("skins.applying") : t("skins.apply")}
          </button>
        </div>
      {:else if profile && shownSkin}
        <p class="caption">{t("skins.current", { name: profile.name })}</p>
        {#if profile.skin}
          <button
            type="button"
            class="pill-button"
            disabled={saving || savedCurrent}
            onclick={saveCurrent}
          >
            {savedCurrent ? t("skins.saved") : saving ? t("skins.saving") : t("skins.saveCurrent")}
          </button>
        {/if}
      {/if}
      {#if profile?.capes.length}
        <fieldset class="capes" onwheel={scrollCapes}>
          <legend class="sr-only">{t("skins.cape")}</legend>
          {#each capeOptions as cape (cape.id)}
            <button
              type="button"
              class="cape"
              class:selected={cape.active}
              aria-pressed={cape.active}
              disabled={busy}
              aria-label={cape.name}
              {@attach tooltip(cape.name)}
              onpointerenter={() => (hoveredCape = cape.id)}
              onpointerleave={() => (hoveredCape = null)}
              onfocus={(event) => {
                if (event.currentTarget.matches(":focus-visible")) focusedCape = cape.id;
              }}
              onblur={() => (focusedCape = null)}
              onclick={() => change(() => api.setCape(cape.id === "none" ? null : cape.id))}
            >
              <span class="cape-art" class:none={!cape.url} aria-hidden="true">
                {#if cape.url}
                  <TextureCrop src={cape.url} x={1} y={1} width={10} height={16} />
                {:else}
                  <svg viewBox="0 0 20 20" aria-hidden="true">
                    <circle cx="10" cy="10" r="7" />
                    <path d="M5 5l10 10" />
                  </svg>
                {/if}
              </span>
            </button>
          {/each}
        </fieldset>
      {/if}
    </aside>

    <div class="content" {@attach scrollFade}>
      {#if !account}
        <p class="notice">{t("skins.signIn")}</p>
      {:else if profileError}
        <p class="notice" role="alert">{t(`errors.${profileError.kind}`)}</p>
      {/if}
      {#if actionError}
        <p class="notice error" role="alert">{t(`errors.${actionError.kind}`)}</p>
      {/if}

      <section class="panel">
        <div class="panel-header">
          <div>
            <h2>{t("skins.library")}</h2>
            {#if !library.length}
              <p>{t("skins.libraryHint")}</p>
            {/if}
          </div>
          <button type="button" class="pill-button primary add" onclick={addSkin}>
            <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12M10 4v12" /></svg>
            {t("skins.add")}
          </button>
        </div>
        {#if library.length}
          <div class="skins">
            {#each library as skin (skin.id)}
              <div class="tile" class:selected={skin.id === selected}>
                <button
                  type="button"
                  class="pick"
                  aria-pressed={selected === skin.id}
                  {@attach tooltip(skin.name)}
                  onclick={() => (selected = skin.id)}
                >
                  <PlayerHead skin={skin.image} name={skin.name} size={44} />
                  <span class="tile-name">{skin.name}</span>
                </button>
                <button
                  type="button"
                  class="icon-button danger remove"
                  aria-label={t("skins.remove")}
                  {@attach tooltip(t("skins.remove"))}
                  onclick={() => removeSkin(skin)}
                >
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </section>

      {#if profile}
        <section class="panel">
          <div class="row">
            <div>
              <h3>{t("skins.reset")}</h3>
              <p>{t("skins.resetHint")}</p>
            </div>
            <button
              type="button"
              class="pill-button"
              disabled={busy}
              onclick={() => change(() => api.resetSkin())}
            >
              {t("skins.resetButton")}
            </button>
          </div>
        </section>
      {/if}
    </div>
  </div>
</section>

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
    grid-template-columns: clamp(244px, 36cqi, 368px) minmax(0, 1fr);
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
    gap: 10px;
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
    gap: 6px;
    width: 100%;
    /* A fieldset is as wide as its content unless told otherwise, which kept the row from
       scrolling. */
    min-width: 0;
    padding: 8px 4px 6px;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    border-top: 1px solid var(--border);
    scrollbar-width: thin;
  }

  .tile {
    position: relative;
  }

  .cape {
    flex: none;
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
    padding: 14px 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: var(--field);
    transition: border-color 150ms var(--ease);
  }

  .cape:where(:hover, :focus-visible):enabled,
  .pick:is(:hover, :focus-visible) {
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

  .tile:hover .remove,
  .tile:focus-within .remove {
    opacity: 1;
  }

  .cape-art {
    width: 30px;
    height: 48px;
    overflow: hidden;
    border-radius: 4px;
  }

  .cape-art.none {
    display: grid;
    place-items: center;
    color: var(--text-2);
  }

  @container (max-width: 310px) {
    .animations span {
      display: none;
    }

    .actions .pill-button {
      padding-inline: 10px;
    }
  }

  @container (max-width: 446px) {
    .panel {
      padding: 14px;
    }

    .panel-header,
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
</style>
