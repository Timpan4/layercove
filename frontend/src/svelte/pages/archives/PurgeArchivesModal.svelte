<script lang="ts">
  import { Trash2, X, Loader2, AlertTriangle } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import { untrack } from 'svelte';
  import { queryKeys } from '../../../api/queryKeys';
  import { formatFileSize } from '../../../utils/file';

  interface PurgeArchivesModalProps {
    onClose: () => void;
    initialDays?: number;
  }

  const DEFAULT_DAYS = 365;
  let { onClose, initialDays }: PurgeArchivesModalProps = $props();
  let days = $state(untrack(() => initialDays) ?? DEFAULT_DAYS);
  let purgeStats = $state(false);
  let debouncedDays = $state(untrack(() => days));
  $effect(() => {
    const value = days;
    const handle = window.setTimeout(() => (debouncedDays = value), 300);
    return () => window.clearTimeout(handle);
  });

  const previewQuery = createQuery(() => ({
    queryKey: ['archive-purge-preview', debouncedDays, purgeStats],
    queryFn: () => api.previewArchivePurge(debouncedDays, purgeStats),
    enabled: debouncedDays >= 1,
  }));

  const purgeMutation = createMutation({
    mutationFn: () => api.executeArchivePurge(days, purgeStats),
    onSuccess: (res) => {
      showToast($t('archivePurge.toast.success', { count: res.deleted }), 'success');
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      queryClient.invalidateQueries({ queryKey: queryKeys.archiveStats() });
      onClose();
    },
    onError: (e: Error) => showToast(e.message || $t('archivePurge.toast.failed'), 'error'),
  });
  const preview = $derived(previewQuery.data);
  const count = $derived(preview?.count ?? 0);
  const totalBytes = $derived(preview?.total_bytes ?? 0);
  const canConfirm = $derived(
    count > 0 && days === debouncedDays && !previewQuery.current.isFetching && !purgeMutation.isPending,
  );
</script>

<Dialog
  label={$t('archivePurge.title')}
  onClose={() => {
    if (!purgeMutation.isPending) onClose();
  }}
>
  <div class="bg-white dark:bg-gray-900 rounded-lg shadow-xl max-w-lg w-full overflow-y-auto max-h-full">
    <div class="flex items-center justify-between p-4 border-b border-gray-200 dark:border-gray-700">
      <h2 class="text-lg font-semibold text-gray-900 dark:text-gray-100 flex items-center gap-2">
        <Trash2 class="w-5 h-5" />
        {$t('archivePurge.title')}
      </h2>
      <button
        onclick={onClose}
        class="text-gray-400 hover:text-gray-600 dark:hover:text-gray-200"
        aria-label={$t('common.close')}
        disabled={purgeMutation.isPending}
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <div class="p-4 space-y-4">
      <p class="text-sm text-gray-600 dark:text-gray-400">{$t('archivePurge.description')}</p>
      <div>
        <label
          for="archive-purge-days"
          class="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1"
        >
          {$t('archivePurge.ageLabel')}
        </label>
        <div class="flex items-center gap-3">
          <input
            id="archive-purge-days"
            type="number"
            min={1}
            max={3650}
            value={days}
            oninput={(e) =>
              (days = Math.max(1, Math.min(3650, parseInt(e.currentTarget.value || '0', 10) || 0)))}
            class="w-24 rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-800 text-sm px-2 py-1 text-gray-900 dark:text-gray-100"
          />
          <span class="text-sm text-gray-600 dark:text-gray-400">{$t('archivePurge.days')}</span>
        </div>
      </div>
      <div class="rounded border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/30 p-3">
        <div class="text-xs font-semibold uppercase tracking-wide text-gray-600 dark:text-gray-300 mb-2">
          {$t('archivePurge.effectsTitle')}
        </div>
        <ul class="text-xs text-gray-700 dark:text-gray-300 space-y-1 list-disc pl-4">
          <li>{$t('archivePurge.effect1')}</li>
          <li>{$t('archivePurge.effect2')}</li>
          <li>{$t('archivePurge.effect3')}</li>
          <li>{$t('archivePurge.effect4')}</li>
        </ul>
      </div>
      <div class="rounded border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/50 p-3">
        {#if previewQuery.current.isLoading || previewQuery.current.isFetching}
          <div class="flex items-center gap-2 text-sm text-gray-500 dark:text-gray-400">
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('archivePurge.previewLoading')}
          </div>
        {:else}
          {#if previewQuery.current.isError}
            <div class="text-sm text-red-600 dark:text-red-400">
              {(previewQuery.current.error as Error | null)?.message ?? $t('archivePurge.previewFailed')}
            </div>
          {:else}
            <div class="text-sm text-gray-900 dark:text-gray-100">
              <div class="font-medium">
                {$t('archivePurge.previewSummary', { count, size: formatFileSize(totalBytes) })}
              </div>
              {#if preview?.sample_filenames && preview.sample_filenames.length > 0}
                <ul class="mt-2 text-xs text-gray-600 dark:text-gray-400 space-y-0.5 list-disc pl-4">
                  {#each preview.sample_filenames as name (name)}
                    <li class="truncate">{name}</li>
                  {/each}
                  {#if count > preview.sample_filenames.length}
                    <li class="list-none italic text-gray-500">
                      {$t('archivePurge.andMore', { count: count - preview.sample_filenames.length })}
                    </li>
                  {/if}
                </ul>
              {/if}
            </div>
          {/if}
        {/if}
      </div>
      <label
        class="flex gap-2 items-start rounded border border-gray-200 dark:border-gray-700 px-3 py-2 cursor-pointer hover:bg-gray-50 dark:hover:bg-gray-800/50"
      >
        <input
          type="checkbox"
          checked={purgeStats}
          onchange={(e) => (purgeStats = e.currentTarget.checked)}
          disabled={purgeMutation.isPending}
          class="mt-0.5 shrink-0"
        />
        <span class="text-xs text-gray-700 dark:text-gray-300">
          <span class="font-medium block mb-0.5">{$t('archivePurge.purgeStatsLabel')}</span>
          <span class="text-gray-500 dark:text-gray-400">{$t('archivePurge.purgeStatsHint')}</span>
        </span>
      </label>
      <div
        class="flex gap-2 items-start text-xs text-amber-700 dark:text-amber-400 bg-amber-50 dark:bg-amber-900/20 rounded px-3 py-2"
      >
        <AlertTriangle class="w-4 h-4 mt-0.5 shrink-0" />
        <span>{$t('archivePurge.warning')}</span>
      </div>
    </div>
    <div class="flex justify-end gap-2 p-4 border-t border-gray-200 dark:border-gray-700">
      <Button variant="secondary" onclick={onClose} disabled={purgeMutation.isPending}>
        {$t('common.cancel')}
      </Button>
      <Button variant="danger" disabled={!canConfirm} onclick={() => purgeMutation.mutate()}>
        {#if purgeMutation.isPending}
          <Loader2 class="w-4 h-4 animate-spin mr-1" />
          {$t('archivePurge.purging')}
        {:else}
          {$t('archivePurge.confirmCta', { count })}
        {/if}
      </Button>
    </div>
  </div>
</Dialog>
