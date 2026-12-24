<script lang="ts">
  import type { Snippet } from "svelte";
  import { openModal } from "#lib/dialog.ts";

  let {
    open = $bindable(),
    title,
    width = 420,
    busy = false,
    onsubmit,
    children,
    actions,
  }: {
    open: boolean;
    title: string;
    width?: number;
    busy?: boolean;
    onsubmit: () => void;
    children: Snippet;
    actions: Snippet;
  } = $props();

  const titleId = $props.id();

  let dialog: HTMLDialogElement;

  $effect(() => {
    if (open) {
      openModal(dialog);
    } else {
      dialog.close();
    }
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!busy) onsubmit();
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={titleId}
  closedby={busy ? "none" : "closerequest"}
  style:--width="{width}px"
  oncancel={(event) => {
    if (busy) event.preventDefault();
    else open = false;
  }}
  onclose={(event) => {
    if (!event.currentTarget.open) open = false;
  }}
>
  <form onsubmit={submit} aria-busy={busy}>
    <h2 id={titleId}>{title}</h2>
    <fieldset disabled={busy}>
      {@render children()}
      <div class="actions">
        {@render actions()}
      </div>
    </fieldset>
  </form>
</dialog>

<style>
  dialog {
    width: min(var(--width), calc(100vw - 32px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    color: var(--text);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.24);
  }

  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
    padding: 24px;
    overflow-wrap: anywhere;
  }

  fieldset {
    display: contents;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: var(--display-weight);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }

  .actions :global(button:hover:enabled) {
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .actions :global(button) {
    min-height: 36px;
    padding: 5px 18px;
    border: none;
    border-radius: var(--radius-sm);
    background: var(--field);
    font-weight: 600;
  }

  .actions :global(.primary) {
    background: var(--accent);
    color: var(--accent-text);
  }

  .actions :global(.danger) {
    background: var(--danger);
    color: #ffffff;
  }

  .actions :global(.primary:hover:enabled) {
    background: var(--accent-hover);
  }

  .actions :global(.danger:hover:enabled) {
    background: var(--danger-hover);
  }

  .actions :global(button:disabled) {
    opacity: 0.6;
  }
</style>
