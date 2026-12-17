<script lang="ts" generics="T extends string">
  import { selectionMotion } from "#lib/selection-motion.ts";

  const slide = selectionMotion();

  let {
    value = $bindable(),
    options,
    name,
    label,
  }: { value: T; options: { value: T; label: string }[]; name: string; label: string } = $props();
</script>

<div class="segmented" role="radiogroup" aria-label={label}>
  {#each options as option (option.value)}
    <label>
      <input type="radio" {name} value={option.value} bind:group={value}>
      <span
        class="selection-mark"
        aria-hidden="true"
        {@attach slide(value === option.value)}
      ></span>
      <span>{option.label}</span>
    </label>
  {/each}
</div>

<style>
  .segmented {
    display: flex;
    isolation: isolate;
    flex: none;
    gap: 2px;
    padding: 4px;
    border-radius: var(--radius-md);
    background: var(--panel-bg);
    box-shadow:
      inset 0 1px 0 var(--edge-top),
      inset 0 0 0 1px var(--border);
    backdrop-filter: var(--glass);
  }

  label {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 32px;
    padding: 0 14px;
    border-radius: var(--radius-sm);
    color: var(--text-2);
    font-size: 13.5px;
    font-weight: 700;
    cursor: pointer;
    transition: color 150ms var(--ease);
  }

  label:hover {
    color: var(--text);
  }

  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  label:has(input:checked) {
    color: var(--accent-fg);
  }

  label:has(input:checked) .selection-mark {
    visibility: visible;
  }

  label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
