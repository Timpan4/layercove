<script lang="ts">
  import { CheckCircle2 } from '@lucide/svelte';
  import { type SystemHealthResult } from '../../../api/client';
  import FindingCard from './FindingCard.svelte';
  import { t } from '../../i18n';

  let { result }: { result: SystemHealthResult } = $props();
</script>

{#if !result.log_available}
  <div
    class="rounded-lg bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 px-4 py-3 text-sm text-amber-700 dark:text-amber-300"
  >
    {$t('systemHealth.logUnavailable')}
  </div>
{:else}
  {#if result.findings.length === 0}
    <div
      class="rounded-lg bg-bambu-green/10 border border-bambu-green/30 px-4 py-3 text-sm text-bambu-green flex items-center gap-2"
    >
      <CheckCircle2 class="w-5 h-5 flex-shrink-0" />
      <span>{$t('systemHealth.clean', { times: result.scanned_entries })}</span>
    </div>
  {:else}
    <div class="space-y-3">
      {#each result.findings as finding (finding.signature_id)}
        <FindingCard {finding} />
      {/each}
    </div>
  {/if}
{/if}
