<script lang="ts">
  import { fade } from "svelte/transition";
  import type { ErrorKind } from "#lib/api.ts";
  import { sizeFormatter } from "#lib/format.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { LOADER_NAMES } from "#lib/loaders.ts";
  import { scrollFade } from "#lib/scroll-fade.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { motionEnabled } from "#lib/state/settings.svelte.ts";
  import { overflowTooltip } from "#lib/tooltip.ts";
  import Dialog from "./Dialog.svelte";
  import DisplayName from "./DisplayName.svelte";

  const launchers =
    "Minecraft Launcher, Prism Launcher, Lunar Client, MultiMC, CurseForge, Modrinth App, ATLauncher";
  const transfer = library.external;
  const available = $derived(transfer.available.length);
  const selected = $derived(transfer.selected.size);
  const current = $derived(transfer.current);
  const removal = $derived(transfer.removal);
  const progress = $derived(transfer.progress);
  const size = $derived(sizeFormatter());
  const exit = $derived({ duration: motionEnabled() ? 155 : 0 });

  function failureMessage(kind: ErrorKind) {
    if (kind === "saveChanged") return t("externalImport.busy");
    if (kind === "contentChanged") return t("externalImport.changed");
    return t(`errors.${kind}`);
  }

  function setRemovalOpen(open: boolean) {
    if (!open) transfer.cancelRemoval();
  }

  // Select all can toggle hundreds of boxes. Animate visible rows and one extra on each side.
  function limitRowMotion(list: HTMLUListElement) {
    if (!motionEnabled() || transfer.items.length <= 8) return;
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries)
          entry.target.toggleAttribute("data-near", entry.isIntersecting);
      },
      { root: list, rootMargin: "84px 0px" },
    );
    list.setAttribute("data-limited", "");
    for (const row of list.children) observer.observe(row);
    return () => {
      observer.disconnect();
      list.removeAttribute("data-limited");
    };
  }

  // Hold the frame at its last measured height until the next ResizeObserver callback.
  function fitContent(content: HTMLElement) {
    const frame = content.parentElement;
    if (!frame || !motionEnabled()) return;
    let previous = 0;
    let animation: Animation | undefined;
    const observer = new ResizeObserver(([entry]) => {
      const height = entry?.contentRect.height ?? 0;
      if (!height || height === previous) return;
      const start = animation ? Number.parseFloat(getComputedStyle(frame).height) : previous;
      previous = height;
      animation?.cancel();
      frame.style.height = `${height}px`;
      const distance = Math.abs(start - height);
      if (!start || distance < 1 || document.hidden) return;
      animation = frame.animate([{ height: `${start}px` }, { height: `${height}px` }], {
        duration: distance < 60 ? 160 : 280,
        easing: "cubic-bezier(0.32, 0.06, 0.22, 1)",
      });
    });
    const revealFocus = () => animation?.cancel();
    content.addEventListener("focusin", revealFocus);
    observer.observe(content);
    return () => {
      observer.disconnect();
      content.removeEventListener("focusin", revealFocus);
      animation?.cancel();
      frame.style.removeProperty("height");
    };
  }
</script>

{#snippet transferProgress(label: string, name: string)}
  <div class="progress reveal">
    <div class="summary">
      {#key label}
        <strong role="status">{label} · <bdi>{name}</bdi></strong>
      {/key}
      {#if progress && progress.totalBytes > 0}
        <span>{size(progress.bytesCopied)} / {size(progress.totalBytes)}</span>
      {/if}
    </div>
    {#if progress && progress.totalBytes > 0}
      {#key label}
        <progress
          aria-label={label}
          max={progress.totalBytes}
          value={progress.bytesCopied}
        ></progress>
      {/key}
    {/if}
  </div>
{/snippet}

<Dialog
  bind:open={transfer.open}
  title={t("externalImport.title")}
  width={580}
  busy={!!current}
  onsubmit={() => transfer.copy()}
>
  {#if transfer.open}
    <div class="frame" out:fade={exit}>
      <div class="content" {@attach fitContent}>
        {#if transfer.loading}
          <p class="placeholder searching" role="status">{t("externalImport.scanning")}</p>
        {:else if transfer.scanError}
          <p class="placeholder error" role="alert">{t(`errors.${transfer.scanError}`)}</p>
        {:else if transfer.items.length === 0}
          <div class="placeholder" role="status" aria-busy={transfer.scanning}>
            {#if transfer.scanning}
              <progress class="refresh" aria-label={t("externalImport.scanning")}></progress>
            {/if}
            <img src="/covers/haven.svg" width="138" height="78" alt="">
            <strong>{t("externalImport.empty")}</strong>
            <p>{t("externalImport.sources", { launchers })}</p>
          </div>
        {:else}
          <p class="reveal">{t("externalImport.hint")}</p>
          <div class="results reveal-panel" aria-busy={transfer.scanning}>
            {#if transfer.scanning}
              <progress class="refresh" aria-label={t("externalImport.scanning")}></progress>
            {/if}
            {#if transfer.items.length > 1 && available}
              <label class="all">
                <input
                  type="checkbox"
                  disabled={transfer.scanning}
                  checked={selected === available}
                  indeterminate={selected > 0 && selected < available}
                  onchange={(event) => transfer.selectAll(event.currentTarget.checked)}
                >
                {t("externalImport.all")}
                {#if selected && transfer.selectedBytes !== null}
                  <span class="total reveal">
                    {t("externalImport.selected", { size: size(transfer.selectedBytes) })}
                  </span>
                {/if}
              </label>
            {/if}
            <ul {@attach scrollFade} {@attach limitRowMotion}>
              {#each transfer.items as item (item.id)}
                {const checked = $derived(transfer.selected.has(item.id))}
                {const copy = $derived(transfer.copied.get(item.id))}
                {const name = $derived(copy?.name ?? item.name)}
                {const inventory = $derived(transfer.inventories.get(item.id))}
                {const removable = $derived(transfer.canRecycle(item))}
                {const error = $derived(transfer.failures.get(item.id))}
                {const loader = $derived(
                  item.loader ? LOADER_NAMES[item.loader.loader] : t("instances.vanilla"),
                )}
                <li class={{ checked, complete: !!copy }}>
                  <label>
                    <input
                      type="checkbox"
                      disabled={transfer.scanning || !transfer.canCopy(item)}
                      checked={checked || !!copy}
                      onchange={(event) => {
                        if (event.currentTarget.checked) transfer.selected.add(item.id);
                        else transfer.selected.delete(item.id);
                      }}
                    >
                    <span class="details">
                      <span class="name">
                        <strong {@attach overflowTooltip(name)}
                          ><bdi><DisplayName {name} /></bdi></strong
                        >
                        {#if copy}
                          <span class="imported copied reveal">
                            {t("externalImport.imported")}
                          </span>
                        {:else if inventory}
                          <span class="amount reveal">{size(inventory.bytes)}</span>
                        {/if}
                      </span>
                      <span>
                        {item.launcher} · {item.version} · {loader}
                        {#if item.loader?.version}
                          {item.loader.version}
                        {/if}
                      </span>
                      <span class="inventory">
                        {#if inventory}
                          <span class="reveal"
                            >{t("externalImport.inventory", {
                              worlds: inventory.worlds,
                              mods: inventory.mods,
                            })}</span
                          >
                        {:else}
                          {inventory === null
                            ? t("externalImport.unknown")
                            : t("externalImport.measuring")}
                        {/if}
                        {#if item.shared}
                          ·
                          <span title={t("externalImport.sharedHint")}
                            >{t("externalImport.shared")}</span
                          >
                        {/if}
                      </span>
                      {#if !copy && item.loader && !item.loader.version}
                        <span>{t("externalImport.automatic", { loader })}</span>
                      {/if}
                      {#if error}
                        <span class="error" role="alert">{failureMessage(error)}</span>
                      {/if}
                      {#if transfer.recycled.has(item.id)}
                        <span class="copied" role="status">{t("externalImport.recycled")}</span>
                      {:else if transfer.recycleFailures.has(item.id)}
                        <span class="error" role="alert">{t("externalImport.recycleFailed")}</span>
                      {:else if copy && !removable && inventory !== undefined}
                        <span class="reveal"
                          >{t("externalImport.retained", { launcher: item.launcher })}</span
                        >
                      {/if}
                    </span>
                  </label>
                  {#if error && error !== "contentChanged"}
                    <button
                      type="button"
                      class="pill-button reveal"
                      disabled={transfer.scanning || !checked}
                      aria-label={`${t("account.retry")} · ${item.name} · ${item.launcher}`}
                      onclick={() => transfer.copy(item.id)}
                    >
                      {t("account.retry")}
                    </button>
                  {:else if removable}
                    <button
                      type="button"
                      class="pill-button reveal"
                      disabled={transfer.scanning}
                      aria-label={`${t("externalImport.remove")} · ${item.name} · ${item.launcher}`}
                      onclick={() => transfer.requestRemoval(item)}
                    >
                      {t("externalImport.remove")}
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          </div>
        {/if}

        {#if current}
          {const label = $derived(
            t(progress?.verifying ? "externalImport.verifying" : "externalImport.copying", {
              number: current.number,
              total: current.total,
            }),
          )}
          {@render transferProgress(label, current.item.name)}
        {:else if transfer.items.length && (transfer.copied.size || transfer.failures.size)}
          <div class="summary" role="status">
            {#if transfer.copied.size}
              <strong class="copied"
                >{t("externalImport.added", { count: transfer.copied.size })}</strong
              >
            {/if}
            {#if transfer.failures.size}
              <span class="error"
                >{t("externalImport.failed", { count: transfer.failures.size })}</span
              >
            {/if}
          </div>
        {:else if transfer.skipped > 0}
          <p role="status">{t("externalImport.skipped", { count: transfer.skipped })}</p>
        {/if}
      </div>
    </div>
  {/if}
  {#snippet actions()}
    <button
      class="rescan"
      type="button"
      disabled={transfer.scanning}
      onclick={() => transfer.scan()}
    >
      {t("externalImport.rescan")}
    </button>
    <button
      type="button"
      class={{ primary: !available && !transfer.scanning && !transfer.scanError }}
      onclick={() => (transfer.open = false)}
    >
      {t("project.close")}
    </button>
    {#if available}
      <button type="submit" class="primary" disabled={transfer.scanning || !selected}>
        {t("externalImport.copy")}
        <span class={["count", { empty: !selected }]}>· {selected}</span>
      </button>
    {/if}
  {/snippet}
</Dialog>

<Dialog
  bind:open={() => !!removal, setRemovalOpen}
  title={t("externalImport.remove")}
  width={470}
  busy={transfer.recycling}
  onsubmit={() => transfer.cancelRemoval()}
>
  {#if removal}
    <div class="frame" out:fade={exit}>
      <div class="content" {@attach fitContent}>
        <strong><bdi>{removal.item.name}</bdi></strong>
        <p>{t("externalImport.removeHint", { launcher: removal.item.launcher })}</p>
        {#if transfer.recycling}
          {@render transferProgress(t("externalImport.compare"), removal.item.name)}
        {/if}
      </div>
    </div>
  {/if}
  {#snippet actions()}
    <button type="submit" class="primary">{t("externalImport.keep")}</button>
    <button
      type="button"
      class="danger"
      disabled={!removal || !transfer.canRecycle(removal.item)}
      onclick={() => transfer.confirmRemoval()}
    >
      {t("externalImport.recycle")}
    </button>
  {/snippet}
</Dialog>

<style>
  p,
  .details,
  .summary,
  .imported {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.4;
  }

  strong {
    color: var(--text);
    font-size: 14px;
    font-weight: 750;
  }

  .frame {
    overflow: clip;
  }

  .content {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
  }

  :global([data-motion="on"]) :is(.searching, .refresh) {
    transition: opacity 140ms var(--ease) 120ms;

    @starting-style {
      opacity: 0;
    }
  }

  .placeholder {
    position: relative;
    display: grid;
    align-content: center;
    justify-items: center;
    gap: 8px;
    min-height: 164px;
    padding-inline: 18px;
    text-align: center;
    text-wrap: balance;
  }

  .placeholder strong {
    font-size: 16px;
  }

  .results {
    position: relative;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }

  ul {
    max-height: clamp(140px, 100dvh - 360px, 360px);
    overflow-y: auto;
    overscroll-behavior: contain;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li,
  label,
  .name,
  .summary {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .all {
    border-block-end: 1px solid var(--border);
    font-size: 13px;
    font-weight: 650;
  }

  .total,
  .amount {
    flex: none;
    margin-inline-start: auto;
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
  }

  .inventory {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  li {
    content-visibility: auto;
    contain-intrinsic-block-size: auto 80px;
  }

  li + li {
    border-block-start: 1px solid var(--border);
  }

  label {
    flex: 1;
    min-width: 0;
    padding: 10px 14px;
  }

  .checked label {
    background: color-mix(in srgb, var(--accent-soft) 46%, transparent);
  }

  input,
  progress {
    accent-color: var(--accent);
  }

  input {
    flex: none;
    display: grid;
    place-content: center;
    width: 18px;
    height: 18px;
    margin: 0;
    appearance: none;
    border: 1.5px solid color-mix(in srgb, var(--text-muted) 70%, transparent);
    border-radius: 6px;
    color: var(--accent-text);
  }

  label:has(input:enabled),
  input:enabled {
    cursor: pointer;
  }

  input:is(:checked, :indeterminate) {
    border-color: transparent;
    background: var(--accent);
  }

  input::after {
    content: "";
    width: 11px;
    height: 9px;
    background: currentColor;
    clip-path: polygon(0 50%, 13% 35%, 38% 65%, 86% 0, 100% 14%, 39% 100%);
    opacity: 0;
    scale: 0.6;
  }

  input:is(:checked, :indeterminate)::after {
    opacity: 1;
    scale: 1;
  }

  input:indeterminate::after {
    clip-path: inset(38% 4% round 1px);
  }

  .complete input:checked {
    color: var(--surface-solid);
    background: var(--ok);
    border-radius: 50%;
  }

  :global([data-motion="on"]) {
    label,
    input {
      transition:
        background-color 155ms var(--ease),
        border-color 155ms var(--ease),
        border-radius 220ms var(--ease),
        scale 200ms var(--spring);
    }

    input::after {
      transition:
        opacity 130ms var(--ease),
        scale 230ms var(--spring);
    }

    label:active input:enabled {
      scale: 0.88;
    }
  }

  @media (forced-colors: active) {
    input {
      appearance: auto;
    }

    input::after {
      display: none;
    }
  }

  label:has(input:enabled):hover {
    background: var(--field);
  }

  :global([data-motion="on"]) ul:global([data-limited]) li:not([data-near]):not(:focus-within) {
    label,
    input,
    input::after,
    .reveal {
      transition: none;
    }
  }

  .details {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    flex: 1;
    min-width: 0;
    gap: 2px;
  }

  .imported {
    flex: none;
  }

  .details strong,
  .progress strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .copied {
    color: var(--ok);
  }

  .error {
    color: var(--danger-text);
  }

  li button {
    margin-inline-end: 10px;
  }

  .progress {
    display: grid;
    gap: 4px;
    font-variant-numeric: tabular-nums;
  }

  .progress span {
    flex: none;
    margin-inline-start: auto;
  }

  progress {
    width: 100%;
    height: 6px;
    overflow: hidden;
    border: none;
    border-radius: 99px;
  }

  progress[value] {
    appearance: none;
    background: var(--field);
  }

  progress::-webkit-progress-bar {
    background: transparent;
  }

  progress::-webkit-progress-value {
    border-radius: inherit;
    background: var(--accent);
  }

  :global([data-motion="on"]) progress::-webkit-progress-value {
    transition: width 120ms linear;
  }

  .refresh {
    position: absolute;
    inset: 0 0 auto;
    height: 3px;
  }

  .rescan {
    margin-inline-end: auto;
  }

  .count {
    font-variant-numeric: tabular-nums;
  }

  .count.empty {
    visibility: hidden;
  }
</style>
