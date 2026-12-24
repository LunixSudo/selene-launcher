<script lang="ts">
  import Select from "#lib/components/Select.svelte";
  import { LANGUAGES, type Locale, locale, setLocale } from "#lib/i18n/index.svelte.ts";

  let { id, failed = $bindable(false) }: { id?: string; failed: boolean } = $props();

  async function choose(next: Locale) {
    failed = false;
    try {
      await setLocale(next);
    } catch {
      failed = true;
    }
  }
</script>

<Select {id} bind:value={locale, choose} options={LANGUAGES} />
