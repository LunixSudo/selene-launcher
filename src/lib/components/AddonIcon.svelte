<script lang="ts">
  import { addonIcon } from "#lib/addon-icon.ts";
  import { imageReady } from "#lib/list-motion.ts";

  let {
    name,
    iconUrl,
    waiting = false,
    allowRequests = true,
  }: {
    name: string;
    iconUrl?: string | null;
    waiting?: boolean;
    allowRequests?: boolean;
  } = $props();

  const LETTER_COLORS = [
    "#3f7d5a",
    "#4a6fb5",
    "#6b4fc4",
    "#a8813c",
    "#b5503e",
    "#4f5368",
    "#b8475e",
    "#2f8a8a",
  ];

  function letterColor(name: string): string {
    let value = 0;
    for (const char of name) {
      value = (value * 31 + char.charCodeAt(0)) >>> 0;
    }
    return LETTER_COLORS[value % LETTER_COLORS.length] ?? "var(--field)";
  }
</script>

<span
  class={["row-icon letter", { waiting: !iconUrl && waiting }]}
  style:--tint={name ? letterColor(name) : "var(--field)"}
  aria-hidden="true"
>
  {Array.from(name)[0]?.toUpperCase()}
  {#if iconUrl}
    {#key iconUrl}
      <img
        class="fade-image"
        alt=""
        referrerpolicy="no-referrer"
        onload={imageReady}
        onerror={(event) => event.currentTarget.setAttribute("hidden", "")}
        {@attach addonIcon(iconUrl, allowRequests)}
      >
    {/key}
  {/if}
</span>

<style>
  .letter {
    position: relative;
    display: grid;
    place-items: center;
    background: var(--tint);
    color: white;
    font-size: 16px;
    font-weight: 800;
    transition:
      background-color 160ms var(--ease),
      color 160ms var(--ease);
  }

  .letter.waiting,
  .letter:has(> img:not([hidden])) {
    background: var(--field);
    color: transparent;
  }

  .letter:has(> :global(img[data-ready]:not([hidden]))) {
    background: transparent;
  }

  .letter img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
  }
</style>
