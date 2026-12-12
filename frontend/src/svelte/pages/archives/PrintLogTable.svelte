<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { createQuery } from '../fleet/queries.svelte';
  import { parseUTCDate } from '../../../utils/date';
  let { archiveId }: { archiveId: number } = $props();
  function formatDuration(seconds: number | null): string {
    if (!seconds || seconds <= 0) return '—';
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    if (h > 0) return `${h}h ${m}m`;
    return `${m}m`;
  }

  function formatDate(isoString: string | null): string {
    if (!isoString) return '—';
    const d = parseUTCDate(isoString);
    return d ? d.toLocaleString() : '—';
  }
  const runsQuery = createQuery(() => ({
    queryKey: ['archive-runs', archiveId],
    queryFn: () => api.getArchiveRuns(archiveId),
  }));
  const runs = $derived(runsQuery.data?.items || []);
</script>

{#if runsQuery.current.isLoading}
  <div class="flex justify-center py-4"><Loader2 class="w-5 h-5 text-bambu-gray animate-spin" /></div>
{:else if runsQuery.current.error}
  <p role="alert">{runsQuery.current.error.message}</p>
{:else if !runs.length}
  <p class="text-sm text-bambu-gray italic py-2">{$t('archives.runLog.empty')}</p>
{:else}
  <div class="overflow-x-auto">
    <table class="w-full text-xs">
      <thead>
        <tr class="text-bambu-gray border-b border-bambu-dark-tertiary">
          <th class="text-left py-1.5 pr-2 font-medium">{$t('archives.runLog.col.date')}</th>
          <th class="text-left py-1.5 pr-2 font-medium">{$t('archives.runLog.col.status')}</th>
          <th class="text-right py-1.5 pr-2 font-medium">{$t('archives.runLog.col.duration')}</th>
          <th class="text-right py-1.5 pr-2 font-medium">{$t('archives.runLog.col.filament')}</th>
          <th class="text-right py-1.5 font-medium">{$t('archives.runLog.col.cost')}</th>
        </tr>
      </thead>
      <tbody>
        {#each runs as run}
          {@const statusClass =
            run.status === 'completed'
              ? 'text-bambu-green'
              : run.status === 'failed'
                ? 'text-red-700 dark:text-red-400'
                : 'text-bambu-gray'}
          <tr class="border-b border-bambu-dark-tertiary/40 last:border-0">
            <td class="py-1.5 pr-2 text-bambu-gray-light">{formatDate(run.started_at || run.created_at)}</td>
            <td class={`py-1.5 pr-2 font-medium ${statusClass}`}>
              {$t(`archives.runLog.status.${run.status}`, { defaultValue: run.status })}
              {#if run.failure_reason}
                <span class="block text-[10px] text-bambu-gray font-normal">
                  {$t(`editArchive.failureReasons.${run.failure_reason}`, {
                    defaultValue: run.failure_reason,
                  })}
                </span>
              {/if}
            </td>
            <td class="py-1.5 pr-2 text-right text-bambu-gray-light">
              {formatDuration(run.duration_seconds)}
            </td>
            <td class="py-1.5 pr-2 text-right text-bambu-gray-light">
              {run.filament_used_grams != null ? `${run.filament_used_grams.toFixed(1)} g` : '—'}
            </td>
            <td class="py-1.5 text-right text-bambu-gray-light">
              {run.cost != null ? run.cost.toFixed(2) : '—'}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
