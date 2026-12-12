<script lang="ts">
  import { type ArchiveSlim } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import FilamentTrends from './FilamentTrends.svelte';
  import { type SpoolFallback, spoolFallbackGrams } from '../../../utils/spoolFallback';
  const t = $derived($translate);

  let {
    archives,
    currency,
    dateFrom,
    dateTo,
    spoolFallback,
  }: {
    archives: ArchiveSlim[];
    currency: string;
    dateFrom?: string;
    dateTo?: string;
    spoolFallback?: SpoolFallback;
  } = $props();
</script>

{#if !archives.length && (spoolFallbackGrams(spoolFallback) ?? 0) <= 0}
  <p class="text-bambu-gray text-center py-4">{t('stats.noPrintData')}</p>
{:else}
  <FilamentTrends {archives} {currency} {dateFrom} {dateTo} {spoolFallback} />
{/if}
