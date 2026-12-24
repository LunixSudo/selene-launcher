<script lang="ts" generics="T extends string">
  import { designLabels } from "#lib/backdrops/labels.ts";
  import { isShader, previewImage } from "#lib/backdrops.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { backdropPreview } from "#lib/state/backdrop-preview.svelte.ts";
  import { currentTheme, settings } from "#lib/state/settings.svelte.ts";

  let {
    value = $bindable(),
    options,
    name,
    label,
    cover = null,
  }: { value: T; options: T[]; name: string; label: string; cover?: string | null } = $props();

  const designs = $derived(
    new Map(settings.customBackdrops.map((entry) => [String(entry.id), entry])),
  );
  const choices = $derived([...options, ...designs.keys()]);

  /** Shader backgrounds show a real frame of themselves; it follows the accent and theme. */
  function picture(kind: string): string | undefined {
    if (kind === "cover") {
      return cover ?? undefined;
    }
    if (!isShader(kind)) {
      return undefined;
    }
    const image = previewImage(kind, settings.accent, currentTheme());
    return `var(--background) url(${image}) center / cover no-repeat`;
  }
</script>

<fieldset class="backdrops">
  <legend class="sr-only">{label}</legend>
  <div class={["gallery", { instance: name === "instance-backdrop" }]}>
    {#each choices as option (option)}
      {const id = $derived(option === "app" ? settings.backdrop : option)}
      {const design = $derived(designs.get(id))}
      {const kind = $derived(design?.shader ?? id)}
      <label class="backdrop radio-card">
        <input type="radio" {name} value={option} bind:group={value}>
        <span
          class="preview {kind}"
          style:background={design ? undefined : picture(kind)}
          aria-hidden="true"
        >
          {#if kind === "none"}
            <svg class="off" viewBox="0 0 20 20" aria-hidden="true">
              <circle cx="10" cy="10" r="7" />
              <path d="M5 5l10 10" />
            </svg>
          {:else if design}
            <span
              class="art"
              style:background={picture(kind)}
              style:filter={design.hue ? `hue-rotate(${design.hue}deg)` : undefined}
              style:transform={design.mirror ? "scaleX(-1)" : undefined}
            ></span>
          {/if}
          <svg class="tick" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M3 8l3.5 3.5L13 5" />
          </svg>
        </span>
        <span class="name">{designs.get(option)?.name ?? t(`backdrops.${option as "none"}`)}</span>
      </label>
    {/each}
  </div>
  {#if name === "backdrop"}
    <div class="tools">
      <button
        type="button"
        class="pill-button"
        aria-haspopup="dialog"
        onclick={() => backdropPreview.open("new")}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12M10 4v12" /></svg>
        {designLabels().create}
      </button>
      {#if designs.has(value)}
        <button
          type="button"
          class="pill-button"
          aria-haspopup="dialog"
          onclick={() => backdropPreview.open("edit")}
        >
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d="m3 13 10-10a2.1 2.1 0 0 1 3 3L6 16l-4 1zM11 5l3 3" />
          </svg>
          {designLabels().edit}
        </button>
      {/if}
    </div>
  {/if}
</fieldset>

<style>
  .backdrops {
    container-type: inline-size;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: none;
  }

  .gallery {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 14px 12px;
  }

  .instance {
    grid-template-columns: repeat(7, minmax(0, 1fr));
  }

  :where(.instance) .backdrop:where(:first-child) {
    grid-column: span 2;
  }

  @container (width < 854px) {
    .gallery {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }

    :where(.instance) .backdrop:where(:nth-child(2)) {
      grid-column: span 2;
    }
  }

  @container (width < 530px) {
    .gallery {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    .gallery.instance {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }

    .instance .backdrop {
      grid-column: span 2;
    }

    .instance .backdrop:nth-child(-n + 2) {
      grid-column: span 3;
      grid-template-rows: max(72px, (100cqi - 12px) * 3 / 16) auto;
    }
  }

  .backdrop {
    display: grid;
    grid-template-rows: clamp(72px, 9.5cqi, 126px) auto;
    gap: 7px;
    min-width: 0;
    cursor: pointer;
  }

  .preview {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    border-radius: var(--radius-md);
    background-color: var(--background);
    box-shadow: inset 0 0 0 1px var(--border);
    transition:
      box-shadow 160ms var(--ease),
      transform 350ms var(--spring);
  }

  .preview.cover {
    image-rendering: pixelated;
  }

  .art {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .tools {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 16px;
  }

  .tools button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  svg {
    width: 22px;
    height: 22px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linejoin: round;
    stroke-linecap: round;
  }

  .tools svg {
    width: 16px;
    height: 16px;
    stroke-width: 1.8;
  }

  .off {
    color: var(--text-muted);
  }

  .tick {
    position: absolute;
    top: 6px;
    right: 6px;
    opacity: 0;
    transform: scale(0.7);
    transition:
      opacity 140ms var(--ease),
      transform 320ms var(--spring);
    padding: 3px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    stroke-width: 2.2;
  }

  .backdrop:hover .preview {
    box-shadow: 0 0 0 2px var(--text-muted);
  }

  .backdrop:has(input:checked) .preview {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .backdrop:has(input:checked) .tick {
    opacity: 1;
    transform: scale(1);
  }

  .backdrop:has(input:focus-visible) .preview {
    outline: 2px solid var(--text);
    outline-offset: 4px;
  }

  .name {
    padding: 0 4px;
    color: var(--text-2);
    font-size: 13px;
    font-weight: 750;
    overflow-wrap: anywhere;
  }

  .backdrop:has(input:checked) .name {
    color: var(--text);
  }

  :global(:where([data-motion="on"])) .backdrop:hover .preview {
    transform: translateY(-2px);
  }

  :global(:where([data-motion="on"])) .backdrop:active .preview {
    transform: scale(0.97);
    transition-duration: 90ms;
  }
</style>
