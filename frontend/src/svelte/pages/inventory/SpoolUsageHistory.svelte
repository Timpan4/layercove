<script lang="ts">
  import { Loader2, Trash2, Clock } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { parseUTCDate } from '../../../utils/date';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { showToast } from '../../toast.svelte';
  import { t as translations } from '../../i18n';

  function formatDate(dateStr: string): string {
    const date = parseUTCDate(dateStr);
    if (!date) return '';
    return (
      date.toLocaleDateString('en-GB', { day: '2-digit', month: '2-digit', year: '2-digit' }) +
      ' ' +
      date.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
    );
  }

  interface SpoolUsageHistoryProps {
    spoolId: number;
  }

  const STATUS_COLORS: Record<string, string> = {
    completed: 'text-bambu-green',
    failed: 'text-red-700 dark:text-red-400',
    aborted: 'text-yellow-700 dark:text-yellow-400',
  };
  let { spoolId }: SpoolUsageHistoryProps = $props();
  const t = $derived($translations);
  const historyQuery = createQuery(() => ({
    queryKey: ['spool-usage', spoolId],
    queryFn: () => api.getSpoolUsageHistory(spoolId),
  }));
  const { data: history, isLoading } = $derived(historyQuery.current);
  const clearMutation = createMutation({
    mutationFn: () => api.clearSpoolUsageHistory(spoolId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['spool-usage', spoolId] });
      showToast(t('inventory.historyCleared'), 'success');
    },
  });
</script>

{#if isLoading}<div class="flex justify-center py-4">
    <Loader2 class="w-5 h-5 animate-spin text-bambu-green" />
  </div>{:else if historyQuery.current.isError}
    <div role="alert" class="text-center py-4">
      {historyQuery.current.error.message}
      <Button variant="secondary" onclick={() => void historyQuery.current.refetch()}>{t('common.retry')}</Button>
    </div>
  {:else if !history || history.length === 0}<div class="text-center py-4 text-bambu-gray text-sm">
    <Clock class="w-5 h-5 mx-auto mb-2 opacity-50" />
    {t('inventory.noUsageHistory')}
  </div>{:else}<div class="space-y-2">
    <div class="flex items-center justify-between">
      <h4 class="text-sm font-medium text-white">{t('inventory.usageHistory')}</h4>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => clearMutation.mutate()}
        disabled={clearMutation.isPending}
        class="text-xs text-bambu-gray hover:text-red-700 dark:hover:text-red-400"
      >
        <Trash2 class="w-3 h-3 mr-1" />
        {t('inventory.clearHistory')}
      </Button>
    </div>
    <div class="max-h-48 overflow-y-auto space-y-1">
      {#each history as record (record.id)}
        <div class="flex items-center justify-between p-2 rounded bg-bambu-dark/50 text-xs">
          <div class="flex-1 min-w-0">
            <span class="text-bambu-gray">{formatDate(record.created_at)}</span>
            {#if record.print_name}<span class="text-white ml-2 truncate" title={record.print_name}>
                {record.print_name}
              </span>{/if}
          </div>
          <div class="flex items-center gap-2 flex-shrink-0 ml-2">
            <span class="text-white font-medium">{record.weight_used.toFixed(1)}g</span>
            <span class="text-bambu-gray">({record.percent_used}%)</span>
            <span class={STATUS_COLORS[record.status] || 'text-bambu-gray'}>
              {record.status}
            </span>
          </div>
        </div>
      {/each}
    </div>
  </div>{/if}
