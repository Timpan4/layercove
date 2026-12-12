<script lang="ts">
  import { AlertTriangle, Loader2, Trash2, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { api } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { formatFileSize } from '../../../utils/file';
  import { resource } from './resource.svelte';
  let { onClose, onChange }: { onClose: () => void; onChange: () => void } = $props();
  let days = $state(90);
  let debouncedDays = $state(90);
  let includeNeverPrinted = $state(true);
  let busy = $state(false);
  $effect(() => {
    const value = days;
    const timer = setTimeout(() => (debouncedDays = value), 300);
    return () => clearTimeout(timer);
  });
  const previewQuery = resource(() => api.previewLibraryPurge(debouncedDays, includeNeverPrinted));
  const preview = $derived(previewQuery.data);
  const count = $derived(preview?.count ?? 0);
  const totalBytes = $derived(preview?.total_bytes ?? 0);
  const canConfirm = $derived(
    !busy && count > 0 && days === debouncedDays && !previewQuery.loading && !previewQuery.error,
  );
  async function purge() {
    if (!canConfirm) return;
    busy = true;
    try {
      const res = await api.executeLibraryPurge(days, includeNeverPrinted);
      showToast($t('libraryPurge.toast.success', { count: res.moved_to_trash }), 'success');
      onChange();
      onClose();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('libraryPurge.toast.failed'), 'error');
    } finally {
      busy = false;
    }
  }
</script>

<div
  role="dialog"
  use:dialog={{ close: onClose, busy }}
  aria-modal="true"
  aria-label={$t('libraryPurge.title')}
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
>
  <div class="bg-white dark:bg-gray-900 rounded-lg shadow-xl max-w-lg w-full max-h-[92dvh] overflow-y-auto">
    <div class="flex items-center justify-between p-4 border-b border-gray-200 dark:border-gray-700">
      <h2 class="text-lg font-semibold text-gray-900 dark:text-gray-100 flex items-center gap-2">
        <Trash2 class="w-5 h-5" />
        {$t('libraryPurge.title')}
      </h2>
      <button
        onclick={onClose}
        class="text-gray-400 hover:text-gray-600 dark:hover:text-gray-200"
        aria-label={$t('common.close')}
        disabled={busy}
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <div class="p-4 space-y-4">
      <p class="text-sm text-gray-600 dark:text-gray-400">
        {$t('libraryPurge.description')}
      </p>

      <div>
        <label for="purge-days" class="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1">
          {$t('libraryPurge.ageLabel')}
        </label>
        <div class="flex items-center gap-3">
          <input
            id="purge-days"
            type="number"
            min={1}
            max={3650}
            value={days}
            oninput={(e) =>
              (days = Math.max(1, Math.min(3650, parseInt(e.currentTarget.value || '0', 10) || 0)))}
            class="w-24 rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-800 text-sm px-2 py-1 text-gray-900 dark:text-gray-100"
          />
          <span class="text-sm text-gray-600 dark:text-gray-400">{$t('libraryPurge.days')}</span>
        </div>
      </div>

      <label class="flex items-center gap-2 text-sm text-gray-700 dark:text-gray-300">
        <input
          type="checkbox"
          checked={includeNeverPrinted}
          onchange={(e) => (includeNeverPrinted = e.currentTarget.checked)}
          class="rounded border-gray-300"
        />
        {$t('libraryPurge.includeNeverPrinted')}
      </label>

      <div class="rounded border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/30 p-3">
        <div class="text-xs font-semibold uppercase tracking-wide text-gray-600 dark:text-gray-300 mb-2">
          {$t('libraryPurge.effectsTitle')}
        </div>
        <ul class="text-xs text-gray-700 dark:text-gray-300 space-y-1 list-disc pl-4">
          <li>{$t('libraryPurge.effect1')}</li>
          <li>{$t('libraryPurge.effect2')}</li>
          <li>{$t('libraryPurge.effect3')}</li>
          <li>{$t('libraryPurge.effect4')}</li>
        </ul>
      </div>

      <div class="rounded border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/50 p-3">
        {#if previewQuery.loading || days !== debouncedDays}<div
            class="flex items-center gap-2 text-sm text-gray-500 dark:text-gray-400"
          >
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('libraryPurge.previewLoading')}
          </div>{:else}{#if previewQuery.error}<div class="text-sm text-red-600 dark:text-red-400">
              {(previewQuery.error as Error | null)?.message ?? $t('libraryPurge.previewFailed')}
            </div>{:else}<div class="text-sm text-gray-900 dark:text-gray-100">
              <div class="font-medium">
                {$t('libraryPurge.previewSummary', { count, size: formatFileSize(totalBytes) })}
              </div>
              {#if preview?.sample_filenames && preview.sample_filenames.length > 0}<ul
                  class="mt-2 text-xs text-gray-600 dark:text-gray-400 space-y-0.5 list-disc pl-4"
                >
                  {#each preview.sample_filenames as name}
                    <li class="truncate">{name}</li>
                  {/each}
                  {#if count > preview.sample_filenames.length}<li class="list-none italic text-gray-500">
                      {$t('libraryPurge.andMore', { count: count - preview.sample_filenames.length })}
                    </li>{/if}
                </ul>{/if}
            </div>{/if}{/if}
      </div>

      <div
        class="flex gap-2 items-start text-xs text-amber-700 dark:text-amber-400 bg-amber-50 dark:bg-amber-900/20 rounded px-3 py-2"
      >
        <AlertTriangle class="w-4 h-4 mt-0.5 shrink-0" />
        <span>{$t('libraryPurge.warning')}</span>
      </div>
    </div>

    <div class="flex justify-end gap-2 p-4 border-t border-gray-200 dark:border-gray-700">
      <Button variant="secondary" onclick={onClose} disabled={busy}>
        {$t('common.cancel')}
      </Button>
      <Button variant="danger" disabled={!canConfirm} onclick={purge}>
        {#if busy}
          <Loader2 class="w-4 h-4 animate-spin mr-1" />
          {$t('libraryPurge.purging')}
        {:else}{$t('libraryPurge.confirmCta', { count })}{/if}
      </Button>
    </div>
  </div>
</div>
