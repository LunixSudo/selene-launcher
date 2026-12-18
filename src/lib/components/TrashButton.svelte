<script lang="ts">
  let {
    label,
    disabled,
    onclick,
  }: {
    label: string;
    disabled: boolean;
    onclick: () => void;
  } = $props();
</script>

<button
  type="button"
  class="icon-button delete"
  aria-label={label}
  title={label}
  {disabled}
  {onclick}
>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <path d="M4 7h16M9 7V4h6v3M7 7l1 14h8l1-14M10 10v7m4-7v7" />
  </svg>
</button>

<style>
  .delete {
    flex: none;
    color: var(--text-2);
  }
  .delete:disabled {
    cursor: default;
  }
  .delete:focus-visible,
  .delete:hover:enabled {
    color: var(--danger-text);
  }
</style>
