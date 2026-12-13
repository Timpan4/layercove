<script lang="ts">
  import { t } from '../../i18n';
  let { i18nKey, values }: { i18nKey: string; values?: Record<string, string> } = $props();
  const parts = $derived(
    $t(i18nKey)
      .split(/<\/?profiles>/)
      .map((part) => part.replace(/\{\{(\w+)\}\}/g, (token, key) => values?.[key] ?? token)),
  );
</script>

{#each parts as part, index}
  {#if index % 2}<a href={'/profiles'} class="text-bambu-green hover:underline">{part}</a>{:else}{part}{/if}
{/each}
