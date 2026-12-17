<script lang="ts" generics="T extends string">
  import { isShader, previewImage } from "#lib/backdrops.ts";
  import { t } from "#lib/i18n/index.svelte.ts";
  import { ACCENTS, currentTheme, settings } from "#lib/state/settings.svelte.ts";

  let {
    value = $bindable(),
    options,
    name,
    label,
    cover = null,
  }: { value: T; options: T[]; name: string; label: string; cover?: string | null } = $props();

  /** "app" previews whatever the launcher itself uses. */
  function art(option: string): string {
    return option === "app" ? settings.backdrop : option;
  }

  /** Shader backgrounds show a real frame of themselves; it follows the accent and theme. */
  function picture(option: string): string | undefined {
    const kind = art(option);
    if (kind === "cover") {
      return cover ?? undefined;
    }
    if (!isShader(kind)) {
      return undefined;
    }
    const image = previewImage(kind, ACCENTS[settings.accent], currentTheme());
    return `var(--background) url(${image}) center / cover no-repeat`;
  }
</script>

<fieldset class="backdrops">
  <legend class="sr-only">{label}</legend>
  <div class="gallery" class:instance={name === "instance-backdrop"}>
    {#each options as option (option)}
      <label class="backdrop radio-card">
        <input type="radio" {name} value={option} bind:group={value}>
        <span class="preview {art(option)}" style:background={picture(option)} aria-hidden="true">
          {#if art(option) === "none"}
            <svg class="off" viewBox="0 0 20 20" aria-hidden="true">
              <circle cx="10" cy="10" r="7" />
              <path d="M5 5l10 10" />
            </svg>
          {/if}
          <svg class="tick" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M3 8l3.5 3.5L13 5" />
          </svg>
        </span>
        <span class="name">{t(`backdrops.${option as "none"}`)}</span>
      </label>
    {/each}
  </div>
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

  svg {
    width: 22px;
    height: 22px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linejoin: round;
    stroke-linecap: round;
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
