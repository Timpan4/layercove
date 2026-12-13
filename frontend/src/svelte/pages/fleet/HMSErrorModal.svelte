<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import { X, AlertTriangle, AlertCircle, ExternalLink, Loader2, Trash2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import {
    type HMSErrorModalProps,
    ERROR_DESCRIPTIONS,
    getSeverityInfo,
    getShortCode,
    filterKnownHMSErrors,
    getHMSHomeUrl,
  } from './HMSErrorModalData';
  import { createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { untrack } from 'svelte';

  let { printerName, errors, onClose, printerId, hasPermission }: HMSErrorModalProps = $props();
  const clearMutation = createMutation({
    mutationFn: () => api.clearHMSErrors(printerId),
    onSuccess: () => {
      showToast($t('hmsErrors.clearSuccess'), 'success');
      onClose();
    },
    onError: () => {
      showToast($t('hmsErrors.clearFailed'), 'error');
    },
  });
  const knownErrors = $derived(filterKnownHMSErrors(errors));
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  const activateActionMutation = createMutation({
    mutationFn: (data: { action: string; print_error: string; job_id: string | null }) =>
      api.executeHMSAction(printerId, {
        action: data.action,
        print_error: data.print_error,
        job_id: data.job_id,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printerId),
      });
      showToast($t('hmsErrors.actionSuccess', 'Action sent to printer'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      showToast(`${$t('hmsErrors.actionFailed', 'Failed to send action')}: ${error.message}`, 'error');
    },
  });
</script>

<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4">
  <div class="bg-bambu-dark-secondary rounded-lg shadow-xl max-w-lg w-full max-h-[80vh] flex flex-col">
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2">
        <AlertTriangle class="w-5 h-5 text-orange-600 dark:text-orange-400" />
        <h2 class="text-lg font-semibold text-white">
          {$t('hmsErrors.title', {
            name: printerName,
          })}
        </h2>
      </div>
      <button onclick={onClose} class="p-1 hover:bg-bambu-dark-tertiary rounded-lg transition-colors">
        <X class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>

    <div class="flex-1 overflow-y-auto p-4">
      {#if knownErrors.length === 0}<div class="text-center py-8 text-bambu-gray">
          <AlertCircle class="w-12 h-12 mx-auto mb-3 opacity-30" />
          <p>{$t('hmsErrors.noErrors')}</p>
        </div>{:else}<div class="space-y-3">
          {#each knownErrors as error, index (`${error.code}-${index}`)}
            {@const { label, color, bgColor, Icon } = getSeverityInfo(error.severity)}
            {@const codeNum = parseInt(error.code.replace('0x', ''), 16) || 0}
            {@const shortCode = getShortCode(error.attr, codeNum)}
            {@const description = ERROR_DESCRIPTIONS[shortCode] ?? $t('hmsErrors.unknownCode')}
            {@const hmsHomeUrl = getHMSHomeUrl()}
            {@const displayCode = shortCode.replace('_', '-')}
            <div class={`p-4 rounded-lg ${bgColor} border border-white/10`}>
              <div class="flex items-start gap-3">
                <Icon class={`w-5 h-5 ${color} flex-shrink-0 mt-0.5`} />
                <div class="flex-1 min-w-0">
                  <div class="flex items-center gap-2 mb-1">
                    <span class={`font-mono text-sm ${color}`}>[{displayCode}]</span>
                    <span class={`text-xs px-2 py-0.5 rounded-full ${bgColor} ${color}`}>
                      {label}
                    </span>
                  </div>
                  <p class="text-sm text-bambu-gray mb-2">{description}</p>
                  {#if error.actions && error.actions.length > 0}<div class="flex flex-wrap gap-2 my-2">
                      {#each error.actions as action (action)}
                        {@const pendingVars = activateActionMutation.variables}
                        {@const isThisPending =
                          activateActionMutation.isPending &&
                          pendingVars?.action === action &&
                          pendingVars?.print_error === (error.full_code || shortCode.replace('_', ''))}
                        <button
                          onclick={() => {
                            activateActionMutation.mutate({
                              action,
                              print_error: error.full_code || shortCode.replace('_', ''),
                              job_id: error.job_id ?? null,
                            });
                          }}
                          disabled={!hasPermission('printers:control') || activateActionMutation.isPending}
                          class="flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium rounded-lg bg-white/10 hover:bg-white/20 active:bg-white/30 text-white border border-white/20 hover:border-white/30 transition-colors disabled:opacity-50 disabled:cursor-not-allowed flex-shrink-0"
                        >
                          {#if isThisPending}<Loader2 class="w-4 h-4 animate-spin" />{/if}
                          {$t(`hmsErrors.actions.${action}`, action)}
                        </button>
                      {/each}
                    </div>{/if}
                  <a
                    href={hmsHomeUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="inline-flex items-center gap-1 text-xs text-bambu-green hover:underline"
                  >
                    <ExternalLink class="w-3 h-3" />
                    {$t('hmsErrors.viewOnWiki')}
                  </a>
                </div>
              </div>
            </div>
          {/each}
        </div>{/if}
    </div>

    <div class="p-4 border-t border-bambu-dark-tertiary flex items-center justify-between gap-3">
      <p class="text-xs text-bambu-gray">
        {$t('hmsErrors.clearInstructions')}
      </p>
      {#if knownErrors.length > 0}<button
          onclick={() => clearMutation.mutate()}
          disabled={!hasPermission('printers:control') || clearMutation.isPending}
          class="flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium rounded-lg bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400 hover:bg-red-200 dark:hover:bg-red-500/30 transition-colors disabled:opacity-50 disabled:cursor-not-allowed flex-shrink-0"
        >
          {#if clearMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Trash2
              class="w-4 h-4"
            />{/if}
          {$t('hmsErrors.clearErrors')}
        </button>{/if}
    </div>
  </div>
</div>
