<script lang="ts">
  import { TrendingDown } from '@lucide/svelte';
  import StockChart from './StockChart.svelte';
  import { t as translations } from '../../i18n';
  import {
    type SkuForecast,
    type ChartDays,
    CHART_COLORS,
    addDays,
    formatDateShort,
    buildProjectionSeries,
    CHART_TIMEFRAMES,
  } from './ForecastPanelTypes';

  let {
    forecasts,
    days: maxDays,
    onDaysChange,
  }: {
    forecasts: SkuForecast[];
    days: ChartDays;
    onDaysChange: (d: ChartDays) => void;
  } = $props();
  const t = $derived($translations);
  const days = $derived(Array.from({ length: maxDays + 1 }, (_, i) => i));
  const series = $derived(
    forecasts.map((f, idx) => ({
      key: f.group.key,
      label: [f.group.brand, f.group.material, f.group.subtype, f.group.colorName].filter(Boolean).join(' '),
      color: CHART_COLORS[idx % CHART_COLORS.length],
      rop: f.reorderPointG,
      points: buildProjectionSeries(f, maxDays),
    })),
  );
  const chartData = $derived(
    days.map((d) => {
      const row: Record<string, number | string> = { day: d, label: formatDateShort(addDays(new Date(), d)) };
      for (const s of series) {
        const pt = s.points.find((p) => p.day === d);
        row[s.key] = pt?.stock ?? 0;
      }
      return row;
    }),
  );
  const lastNonZeroDay = $derived.by(() => {
    for (let d = maxDays; d >= 0; d--) {
      if (series.some((s) => (chartData[d]?.[s.key] as number) > 0)) return d;
    }
    return maxDays;
  });
  const trimmedData = $derived(chartData.slice(0, lastNonZeroDay + 1));
</script>

<div class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary p-4">
  <div class="flex items-center gap-2 mb-4">
    <TrendingDown class="w-4 h-4 text-bambu-green" />
    <h3 class="text-sm font-semibold text-white">{t('forecast.chartTitle')}</h3>
    <span class="text-xs text-bambu-gray ml-1 hidden sm:inline">{t('forecast.dashedLinesROP')}</span>
    <div class="ml-auto flex items-center bg-bambu-dark-tertiary rounded-lg p-0.5">
      {#each CHART_TIMEFRAMES as tf (tf.value)}
        <button
          onclick={() => onDaysChange(tf.value)}
          class={`px-2.5 py-1 text-xs font-medium rounded-md transition-colors ${
            maxDays === tf.value
              ? 'bg-bambu-dark-secondary text-white shadow'
              : 'text-bambu-gray hover:text-white'
          }`}
        >
          {tf.label}
        </button>
      {/each}
    </div>
  </div>
  <StockChart rows={trimmedData} {series} />
</div>
