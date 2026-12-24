<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { serverText as s } from "#lib/i18n/local-servers.ts";
  import { popup } from "#lib/popup.ts";
  import { library } from "#lib/state/instances.svelte.ts";
  import { isPackFile } from "#lib/state/pack-imports.svelte.ts";
  import { importArchives } from "#lib/state/server-imports.svelte.ts";

  let dragging = $state(false);

  function reportFailure() {
    void api.logUiError("File drag and drop is unavailable").catch(() => {});
  }

  onMount(() => {
    let active = true;
    const unlisten = getCurrentWebview()
      .onDragDropEvent(({ payload }) => {
        if (!active) return;
        if (payload.type === "enter") dragging = payload.paths.some(isPackFile);
        if (payload.type === "leave" || payload.type === "drop") dragging = false;
        if (payload.type === "drop")
          void importArchives(payload.paths, (paths) => library.imports.fromFiles(paths));
      })
      .catch(reportFailure);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.()).catch(reportFailure);
    };
  });
</script>

{#if dragging}
  <div class="overlay" transition:popup={0}>
    <div class="target">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v12M6 10l6 6 6-6M5 20h14" /></svg>
      <p>{s("dropFiles")}</p>
    </div>
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: var(--titlebar-height) 0 0;
    z-index: 100;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgb(0 0 0 / 0.18);
    backdrop-filter: var(--overlay-blur, blur(8px));
    pointer-events: none;
  }

  .target {
    display: grid;
    place-items: center;
    gap: 12px;
    width: 100%;
    height: 100%;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: var(--surface);
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: var(--display-weight);
  }

  svg {
    width: 40px;
    height: 40px;
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  p {
    margin: 0;
  }
</style>
