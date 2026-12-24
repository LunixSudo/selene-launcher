<script lang="ts">
  let { name }: { name: string } = $props();
  const suffix = $derived(/(?: \([^()]{1,24}\)|（副本）)(?: \(\d+\))?$/u.exec(name)?.[0]);
</script>

{#if suffix && suffix.length < name.length}
  <span class="numbered"><bdi>{name.slice(0, -suffix.length)}</bdi><span>{suffix}</span></span>
{:else}
  {name}
{/if}

<style>
  .numbered {
    display: inline-flex;
    max-width: 100%;
    min-width: 0;
    vertical-align: bottom;
    align-items: baseline;
    white-space: pre;
  }

  bdi {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .numbered > span {
    flex: none;
  }
</style>
