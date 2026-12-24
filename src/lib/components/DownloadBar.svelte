<script lang="ts">
  let { label, percent }: { label: string; percent: number | null } = $props();
</script>

<span
  class={["bar", { waiting: percent === null }]}
  role="progressbar"
  aria-label={label}
  aria-valuenow={percent ?? undefined}
>
  <span style:transform={`scaleX(${(percent ?? 0) / 100})`}></span>
</span>

<style>
  .bar {
    display: block;
    height: 4px;
    margin-top: 3px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--field);
  }

  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transform-origin: left center;
  }

  :global([data-motion="on"]) .bar span {
    transition: transform 160ms var(--ease);
  }

  .bar.waiting {
    background:
      linear-gradient(90deg, var(--field) 12%, var(--accent) 50%, var(--field) 88%) 50% / 200% 100%;
  }

  :global([data-motion="on"]) .bar.waiting {
    animation: waiting 1.65s ease-in-out infinite alternate var(--loop-state);
  }

  @keyframes waiting {
    from {
      background-position: 100%;
    }
    to {
      background-position: 0;
    }
  }
</style>
