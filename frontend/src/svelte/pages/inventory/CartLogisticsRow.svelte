<script lang="ts">
  import { AlertTriangle, Check, Trash2 } from '@lucide/svelte';
  import { type ShoppingListItem } from '../../../api/client';
  import StockChart from './StockChart.svelte';
  import { t as translations } from '../../i18n';
  import { type SkuForecast, addDays, formatDateShort } from './ForecastPanelTypes';

  let {
    item,
    forecast: f,
    globalLeadTime,
    canWrite,
    onRemove,
  }: {
    item: ShoppingListItem;
    forecast: SkuForecast | null;
    globalLeadTime: number;
    canWrite: boolean;
    onRemove: () => void;
  } = $props();
  const t = $derived($translations);
  const label = $derived(
    [item.brand, item.material, item.subtype, item.color_name].filter(Boolean).join(' '),
  );
  // Build a timeline showing stock depletion, arrival bump, then post-arrival depletion.
  // Two points are inserted at day `lt` (just-before and just-after arrival) so the
  // chart shows a clean vertical step rather than a smooth interpolated slope.
  const chartData = $derived.by(() => {
    if (!f || f.dailyRateG === null || f.dailyRateG <= 0) return null;
    const rate = f.dailyRateG;
    const lt = f.effectiveLeadTimeDays;
    const avgSpoolG = f.totalSpools > 0 ? f.totalLabelG / f.totalSpools : 1000;
    const arrivalG = item.quantity_spools * avgSpoolG;

    const stockAtArrival = Math.max(0, f.totalRemainingG - rate * lt);
    const peakG = stockAtArrival + arrivalG;
    const daysPostArrival = Math.ceil(peakG / rate);
    const clampedMax = Math.min(lt + daysPostArrival + 5, 365);

    type Point = {
      day: number;
      label: string;
      stock: number;
      rop: number;
      safetyStock: number;
      arrival?: boolean;
    };
    const points: Point[] = [];

    for (let d = 0; d <= clampedMax; d++) {
      const dateLabel = formatDateShort(addDays(new Date(), d));
      if (d === lt) {
        // Just before arrival — pre-bump stock level
        points.push({
          day: d,
          label: dateLabel,
          stock: Math.round(stockAtArrival),
          rop: Math.round(f.reorderPointG),
          safetyStock: Math.round(f.safetyStockG),
        });
        // Just after arrival — post-bump peak (same x label, creates the vertical step)
        points.push({
          day: d,
          label: dateLabel,
          stock: Math.round(peakG),
          rop: Math.round(f.reorderPointG),
          safetyStock: Math.round(f.safetyStockG),
          arrival: true,
        });
      } else {
        const stock =
          d < lt ? Math.max(0, f.totalRemainingG - rate * d) : Math.max(0, peakG - rate * (d - lt));
        points.push({
          day: d,
          label: dateLabel,
          stock: Math.round(stock),
          rop: Math.round(f.reorderPointG),
          safetyStock: Math.round(f.safetyStockG),
        });
      }
    }

    return { points, lt, maxDays: clampedMax, arrivalG, peakG, stockAtArrival };
  });
  // Determine break scenario: stock hits zero before arrival
  const stockBreaksAt = $derived.by(() => {
    if (!f || f.dailyRateG === null || f.dailyRateG <= 0) return null;
    const zeroDay = Math.floor(f.totalRemainingG / f.dailyRateG);
    if (zeroDay < f.effectiveLeadTimeDays) return zeroDay;
    return null;
  });
  const hasBreak = $derived(stockBreaksAt !== null);
</script>

<div class={`px-4 py-4 ${hasBreak ? 'bg-red-500/5' : ''}`}>
  <div class="flex items-center justify-between mb-3">
    <div class="flex items-center gap-2 min-w-0">
      {#if hasBreak}<AlertTriangle
          class="w-4 h-4 text-red-600 dark:text-red-400 flex-shrink-0"
        />{:else}<Check class="w-4 h-4 text-bambu-green/60 flex-shrink-0" />{/if}
      <span class="text-sm font-medium text-white truncate">{label}</span>
      <span class="text-xs text-bambu-gray flex-shrink-0"
        >{t('forecast.spoolCount', { count: item.quantity_spools })} ordered</span
      >
    </div>
    {#if canWrite}<button
        onclick={onRemove}
        class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors flex-shrink-0"
      >
        <Trash2 class="w-3.5 h-3.5" />
      </button>{/if}
  </div>

  {#if hasBreak}<div
      class="mb-3 px-3 py-2 rounded-lg bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/20 text-xs text-red-700 dark:text-red-300"
    >
      <span class="font-medium">{t('forecast.stockBreakIn', { days: stockBreaksAt })}</span>
      {' '}{t('forecast.stockRunsOutBefore', { lt: f!.effectiveLeadTimeDays })}
      {#if f!.dailyRateG !== null}<span>
          {t('forecast.atRate', { rate: f!.dailyRateG.toFixed(1) })}{' '}
          <span class="font-semibold"
            >{t('forecast.moreSpools', {
              count: Math.ceil(
                (f!.dailyRateG * f!.effectiveLeadTimeDays - f!.totalRemainingG) /
                  (f!.totalLabelG / (f!.totalSpools || 1) || 1000),
              ),
            })}</span
          >
          {' '}{t('forecast.bridgeGap')}
        </span>{/if}
    </div>{/if}

  {#if !f || f.dailyRateG === null}<div class="py-4 text-center text-xs text-bambu-gray">
      {t('forecast.noUsageData')}
    </div>{:else if chartData}
    <div class="grid grid-cols-5 gap-2 mb-3">
      <div class="bg-bambu-dark-tertiary/40 rounded-lg px-2.5 py-2 text-center">
        <div class="text-xs text-bambu-gray mb-0.5">{t('forecast.stock')}</div>
        <div class="text-sm font-semibold text-white">{Math.round(f.totalRemainingG)}g</div>
      </div>
      <div class="bg-bambu-dark-tertiary/40 rounded-lg px-2.5 py-2 text-center">
        <div class="text-xs text-bambu-gray mb-0.5">{t('forecast.leadTime')}</div>
        <div class="text-sm font-semibold text-white">{f.effectiveLeadTimeDays}d</div>
        <div class="text-[10px] text-bambu-gray/60">
          max(g:{globalLeadTime}, sku:{f.settings?.lead_time_days ?? 0})
        </div>
      </div>
      <div class="bg-bambu-dark-tertiary/40 rounded-lg px-2.5 py-2 text-center">
        <div class="text-xs text-bambu-gray mb-0.5">{t('forecast.safetyMarginLabel')}</div>
        <div class="text-sm font-semibold text-white">{Math.round(f.safetyStockG)}g</div>
      </div>
      <div
        class={`rounded-lg px-2.5 py-2 text-center ${hasBreak ? 'bg-red-100 dark:bg-red-500/15' : 'bg-bambu-dark-tertiary/40'}`}
      >
        <div class="text-xs text-bambu-gray mb-0.5">{t('forecast.daysLeft')}</div>
        <div
          class={`text-sm font-semibold ${hasBreak ? 'text-red-700 dark:text-red-400' : 'text-green-700 dark:text-green-400'}`}
        >
          {f.daysRemaining ?? '—'}d
        </div>
      </div>
      {#if chartData}<div class="bg-bambu-green/15 rounded-lg px-2.5 py-2 text-center">
          <div class="text-xs text-bambu-gray mb-0.5">{t('forecast.onArrival')}</div>
          <div class="text-sm font-semibold text-bambu-green">{Math.round(chartData.arrivalG)}g</div>
          <div class="text-[10px] text-bambu-gray/60">
            +{t('forecast.spoolCount', { count: item.quantity_spools })}
          </div>
        </div>{/if}
    </div>

    <StockChart
      rows={chartData.points}
      series={[{ key: 'stock', color: '#1DB954', label: t('forecast.stock'), rop: f.reorderPointG }]}
      arrival={chartData.lt}
      quantity={chartData.arrivalG}
      safety={f.safetyStockG}
      outage={stockBreaksAt}
    />

    <div class="flex flex-wrap items-center gap-3 mt-2 text-[10px] text-bambu-gray">
      <span class="flex items-center gap-1"
        ><span class="inline-block w-4 border-t-2 border-yellow-400 border-dashed"></span>
        {t('forecast.ropLabel')}</span
      >
      <span class="flex items-center gap-1"
        ><span class="inline-block w-4 border-t border-bambu-gray border-dashed"></span>
        {t('forecast.safetyStockLegend')}</span
      >
      <span class="flex items-center gap-1"
        ><span class="inline-block w-4 border-t-2 border-blue-400 border-dashed"></span>
        {t('forecast.stockArrivalLegend')}</span
      >
      {#if hasBreak}<span class="flex items-center gap-1 text-red-700 dark:text-red-400"
          ><span class="inline-block w-4 border-t-2 border-red-400"></span>
          {t('forecast.stockoutLegend')}</span
        >{/if}
    </div>
  {/if}
</div>
