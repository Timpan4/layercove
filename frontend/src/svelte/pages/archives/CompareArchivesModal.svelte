<script lang="ts">
  import { X, Loader2, AlertTriangle, Check } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { api } from '../../../api/client';
  import { createQuery } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  let { archiveIds, onClose }: { archiveIds: number[]; onClose: () => void } = $props();
  const comparisonQuery = createQuery(() => ({
    queryKey: ['archive-comparison', archiveIds],
    queryFn: () => api.compareArchives(archiveIds),
  }));
  const comparison = $derived(comparisonQuery.data);
  const isLoading = $derived(comparisonQuery.current.isLoading);
  const error = $derived(comparisonQuery.current.error);
</script>

<Dialog label={`Compare Archives (${archiveIds.length})`} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-lg max-w-4xl w-full max-h-[90vh] flex flex-col border border-bambu-dark-tertiary"
  >
    <!-- Header -->
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
      <h3 class="text-lg font-semibold text-white">Compare Archives ({archiveIds.length})</h3>
      <button
        aria-label={$t('common.close') + ' ' + $t('nav.archives')}
        onclick={onClose}
        class="text-bambu-gray hover:text-white p-1"
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <!-- Content -->
    <div class="flex-1 overflow-auto p-4 bg-bambu-dark-secondary">
      {#if isLoading}
        <div class="flex items-center justify-center py-12">
          <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
        </div>
      {:else}
        {#if error}
          <div class="text-center py-12 text-red-700 dark:text-red-400">
            <AlertTriangle class="w-12 h-12 mx-auto mb-4 opacity-50" />
            <p>Failed to load comparison</p>
            <p class="text-sm text-bambu-gray mt-2">
              {error instanceof Error ? error.message : 'Unknown error'}
            </p>
          </div>
        {:else}
          {#if comparison}
            <div class="space-y-6">
              <!-- Archive Headers -->
              <div class="overflow-x-auto">
                <table class="w-full">
                  <thead>
                    <tr>
                      <th class="text-left text-sm text-bambu-gray font-medium pb-2 pr-4 min-w-[150px]">
                        Setting
                      </th>
                      {#each comparison.archives as archive (archive.id)}
                        <th class="text-left text-sm font-medium pb-2 px-2 min-w-[120px]">
                          <div class="text-white truncate max-w-[150px]" title={archive.print_name}>
                            {archive.print_name}
                          </div>
                          <div
                            class={`text-xs ${
                              archive.status === 'completed'
                                ? 'text-status-ok'
                                : archive.status === 'failed'
                                  ? 'text-status-error'
                                  : 'text-bambu-gray'
                            }`}
                          >
                            {archive.status}
                          </div>
                        </th>
                      {/each}
                    </tr>
                  </thead>
                  <tbody class="divide-y divide-bambu-gray/20">
                    {#each comparison.comparison as field (field.field)}
                      <tr class={field.has_difference ? 'bg-yellow-500/5' : ''}>
                        <td class="py-2 pr-4 text-sm">
                          <div class="flex items-center gap-2">
                            {#if field.has_difference}
                              <AlertTriangle
                                class="w-3 h-3 text-yellow-600 dark:text-yellow-400 flex-shrink-0"
                              />
                            {/if}
                            <span
                              class={field.has_difference
                                ? 'text-yellow-700 dark:text-yellow-400'
                                : 'text-bambu-gray'}
                            >
                              {field.label}
                            </span>
                          </div>
                        </td>
                        {#each field.values as value}
                          <td class="py-2 px-2 text-sm text-white">
                            {#if value == null}
                              <span class="text-bambu-gray/50">-</span>
                            {:else}
                              {value}{#if field.unit}<span class="text-bambu-gray ml-1">
                                  {field.unit}
                                </span>{/if}
                            {/if}
                          </td>
                        {/each}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
              <!-- Differences Summary -->
              {#if comparison.differences.length > 0}
                <div
                  class="p-4 bg-yellow-50 border border-yellow-300 dark:bg-yellow-500/10 dark:border-yellow-500/30 rounded-lg"
                >
                  <h4
                    class="text-sm font-medium text-yellow-700 dark:text-yellow-400 mb-2 flex items-center gap-2"
                  >
                    <AlertTriangle class="w-4 h-4" />
                    {comparison.differences.length} Difference{comparison.differences.length > 1 ? 's' : ''} Found
                  </h4>
                  <ul class="text-sm text-white/80 space-y-1">
                    {#each comparison.differences.slice(0, 5) as diff (diff.field)}
                      <li>
                        <span class="text-yellow-700 dark:text-yellow-400">{diff.label}</span>: {diff.values.join(
                          ' vs ',
                        )}
                        {diff.unit || ''}
                      </li>
                    {/each}
                    {#if comparison.differences.length > 5}
                      <li class="text-bambu-gray">...and {comparison.differences.length - 5} more</li>
                    {/if}
                  </ul>
                </div>
              {/if}
              <!-- Success Correlation -->
              {#if comparison.success_correlation.has_both_outcomes}
                <div class="p-4 bg-bambu-dark rounded-lg">
                  <h4 class="text-sm font-medium text-white mb-3 flex items-center gap-2">
                    <Check class="w-4 h-4 text-bambu-green" />
                    Success/Failure Analysis
                  </h4>
                  <div class="flex items-center gap-4 text-sm mb-3">
                    <span class="text-bambu-green">
                      {comparison.success_correlation.successful_count} successful
                    </span>
                    <span class="text-red-700 dark:text-red-400">
                      {comparison.success_correlation.failed_count} failed
                    </span>
                  </div>
                  {#if comparison.success_correlation.insights && comparison.success_correlation.insights.length > 0}
                    <div class="space-y-2">
                      {#each comparison.success_correlation.insights as insight (insight.field)}
                        <div class="text-sm p-2 bg-bambu-dark-secondary rounded">
                          <span class="text-white font-medium">{insight.label}:</span>{' '}
                          <span class="text-white/80">{insight.insight}</span>
                        </div>
                      {/each}
                    </div>
                  {:else}
                    <p class="text-sm text-bambu-gray">
                      No clear correlations found between settings and outcomes.
                    </p>
                  {/if}
                </div>
              {:else}
                <div class="p-4 bg-bambu-dark rounded-lg text-sm text-bambu-gray">
                  <p>
                    {comparison.success_correlation.message ||
                      'Need both successful and failed prints for correlation analysis.'}
                  </p>
                </div>
              {/if}
            </div>
          {/if}
        {/if}
      {/if}
    </div>
    <!-- Footer -->
    <div class="p-4 border-t border-bambu-dark-tertiary">
      <Button variant="secondary" onclick={onClose} class="w-full">Close</Button>
    </div>
  </div>
</Dialog>
