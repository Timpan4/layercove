<script lang="ts">
  import { AlertTriangle, TrendingDown, Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import { resource } from './requests.svelte';
  const t = $derived($translate);

  let {
    size = 1,
    dateFrom,
    dateTo,
    createdById,
  }: {
    size?: 1 | 2 | 4;
    dateFrom?: string;
    dateTo?: string;
    createdById?: number;
  } = $props();
  const hasDateRange = $derived(!!(dateFrom || dateTo));
  const analysisRequest = resource(() =>
    api.getFailureAnalysis({
      ...(hasDateRange ? { dateFrom, dateTo } : { allTime: true }),
      createdById,
    }),
  );
  const analysis = $derived(analysisRequest.data);
  const isLoading = $derived(analysisRequest.isLoading);
  const maxReasons = $derived(size === 1 ? 5 : size === 2 ? 8 : 999);
  const allReasons = $derived(Object.entries(analysis?.failures_by_reason ?? {}).sort(([, a], [, b]) => b - a));
  const topReasons = $derived(allReasons.slice(0, maxReasons));
  const hasMore = $derived(allReasons.length > maxReasons);
</script>

{#if isLoading}
  <div class="flex justify-center py-4"><Loader2 class="w-6 h-6 text-bambu-green animate-spin" /></div>
{:else if analysisRequest.error}
  <p role="alert" class="text-red-500">{analysisRequest.error.message}</p>
{:else if !analysis || analysis.total_prints === 0}
  <p class="text-bambu-gray text-center py-4">
    {hasDateRange ? t('stats.noPrintDataInRange') : t('stats.noPrintData')}
  </p>
{:else}
  <div class={`${size >= 2 ? 'flex gap-8' : 'space-y-4'}`}>
    <div class={size >= 2 ? 'min-w-0 flex-1' : ''}>
      <div class="flex items-center gap-4">
        <div class="flex items-center gap-2">
          <AlertTriangle
            class={`w-5 h-5 ${analysis.failure_rate > 20 ? 'text-status-error' : analysis.failure_rate > 10 ? 'text-status-warning' : 'text-status-ok'}`}
          />
          <span class={`font-bold text-white ${size >= 2 ? 'text-3xl' : 'text-2xl'}`}>
            {analysis.failure_rate.toFixed(1)}%
          </span>
        </div>
      </div>
      <div class="text-sm text-bambu-gray mt-1">
        {t('stats.failedPrintsCount', { failed: analysis.failed_prints, total: analysis.outcome_prints })}
      </div>
      <p class="text-xs text-bambu-gray mt-1">{t('stats.failureRateExclusions')}</p>
      {#if analysis.trend && analysis.trend.length >= 2}
        <div class={`${size >= 2 ? 'mt-4' : 'mt-2 pt-2 border-t border-bambu-dark-tertiary'}`}>
          <div class="flex items-center gap-2 text-sm">
            <TrendingDown
              class={`w-4 h-4 ${
                analysis.trend[analysis.trend.length - 1].failure_rate <
                analysis.trend[analysis.trend.length - 2].failure_rate
                  ? 'text-status-ok'
                  : 'text-status-error'
              }`}
            />
            <span class="text-bambu-gray">
              {t('stats.lastWeekRate', {
                rate: analysis.trend[analysis.trend.length - 1].failure_rate.toFixed(1),
              })}
            </span>
          </div>
        </div>
      {/if}
    </div>
    {#if topReasons.length > 0}
      <div class={`flex-1 ${size >= 2 ? 'border-l border-bambu-dark-tertiary pl-8' : 'pt-2'}`}>
        <p class="text-xs text-bambu-gray font-medium mb-2">
          {size >= 2 ? t('stats.failureReasons') : t('stats.topFailureReasons')}
        </p>
        <div class={`${size === 4 ? 'grid grid-cols-2 gap-x-6 gap-y-1' : 'space-y-1'}`}>
          {#each topReasons as [reason, count] (reason)}
            <div class="flex items-center justify-between text-sm">
              <span class={`text-white truncate ${size === 4 ? 'max-w-[200px]' : 'max-w-[160px]'}`}>
                {reason
                  ? t(`editArchive.failureReasons.${reason}`, { defaultValue: reason })
                  : t('common.unknown')}
              </span>
              <span class="text-bambu-gray ml-2">{count}</span>
            </div>
          {/each}
        </div>
        {#if hasMore}
          <p class="text-xs text-bambu-gray mt-2">{t('common.more', { count: allReasons.length - maxReasons })}</p>
        {/if}
      </div>
    {/if}
  </div>
{/if}
