<script lang="ts">
  import { overflowTooltip } from "#lib/tooltip.ts";
  import DisplayName from "./DisplayName.svelte";

  let {
    value = $bindable(),
    label,
    requested,
    resolved,
    placeholder = "",
    required = false,
  }: {
    value: string;
    label: string;
    requested: string;
    resolved: string;
    placeholder?: string;
    required?: boolean;
  } = $props();
</script>

<label class="form-field">
  <span class="name-label">
    {label}
    {#if resolved && resolved !== requested.trim()}
      <span class="preview reveal" {@attach overflowTooltip(resolved)}>
        <span aria-hidden="true">→</span>
        <DisplayName name={resolved} />
      </span>
    {/if}
  </span>
  <input bind:value {placeholder} {required} maxlength="64">
</label>

<style>
  .form-field {
    grid-template-columns: minmax(0, 1fr);
  }

  .name-label,
  .preview {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    white-space: nowrap;
  }

  .preview {
    color: var(--accent-fg);
  }
</style>
