<script lang="ts">
  import { type ArchiveSlim } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import MetricToggle from './MetricToggle.svelte';
  import Donut from './Donut.svelte';
  import UsageArea from './UsageArea.svelte';
  import { type Metric, HOUR_LABELS } from './metrics';
  import { parseUTCDate } from '../../../utils/date';
  import { formatWeight, resolveFilamentGrams } from '../../../utils/weight';
  import { type SpoolFallback, spoolFallbackGrams, untrackedFilamentLabel } from '../../../utils/spoolFallback';
  const t = $derived($translate);

  interface FilamentTrendsProps {
    archives: ArchiveSlim[];
    currency?: string;
    dateFrom?: string;
    dateTo?: string;
    spoolFallback?: SpoolFallback;
  }

  const COLORS = ['#00ae42', '#3b82f6', '#f59e0b', '#ef4444', '#8b5cf6', '#ec4899', '#14b8a6', '#f97316'];

  const DAY_NAMES = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  let { archives, currency = '$', dateFrom, dateTo, spoolFallback }: FilamentTrendsProps = $props();
  let filamentTypeMetric = $state<Metric>('weight');
  let colorMetric = $state<Metric>('weight');
  const dailyData = $derived.by(() => {
    const dataMap = new Map<string, { date: string; filament: number; cost: number; prints: number }>();

    archives.forEach((archive) => {
      const date = parseUTCDate(archive.completed_at || archive.created_at) || new Date();
      // Use local date string for grouping
      const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

      const existing = dataMap.get(key) || { date: key, filament: 0, cost: 0, prints: 0 };
      existing.filament += archive.filament_used_grams || 0;
      existing.cost += archive.cost || 0;
      existing.prints += archive.quantity || 1;
      dataMap.set(key, existing);
    });

    return Array.from(dataMap.values())
      .sort((a, b) => a.date.localeCompare(b.date))
      .map((d) => ({
        ...d,
        dateLabel: new Date(d.date + 'T00:00:00').toLocaleDateString('en-US', { month: 'short', day: 'numeric' }),
      }));
  });
  const spanDays = $derived.by(() => {
    if (dateFrom && dateTo) {
      return Math.max((new Date(dateTo).getTime() - new Date(dateFrom).getTime()) / 86400000, 0) + 1;
    }
    if (dateFrom) {
      return Math.max((Date.now() - new Date(dateFrom).getTime()) / 86400000, 0) + 1;
    }
    if (archives.length < 2) return 0;
    const times = archives.map((a) => new Date(a.completed_at || a.created_at).getTime());
    return (Math.max(...times) - Math.min(...times)) / 86400000;
  });
  const hourlyData = $derived.by(() => {
    if (spanDays > 7) return [];

    const dataMap = new Map<string, { date: string; filament: number; cost: number; prints: number }>();
    const multiDay = spanDays > 1;

    archives.forEach((archive) => {
      const date = parseUTCDate(archive.completed_at || archive.created_at) || new Date();
      const h = date.getHours();
      const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}T${String(h).padStart(2, '0')}`;

      const existing = dataMap.get(key) || { date: key, filament: 0, cost: 0, prints: 0 };
      existing.filament += archive.filament_used_grams || 0;
      existing.cost += archive.cost || 0;
      existing.prints += archive.quantity || 1;
      dataMap.set(key, existing);
    });

    return Array.from(dataMap.values())
      .sort((a, b) => a.date.localeCompare(b.date))
      .map((d) => {
        const [datePart, hourPart] = d.date.split('T');
        const dt = new Date(datePart + 'T00:00:00');
        const h = parseInt(hourPart, 10);
        const label = multiDay ? `${DAY_NAMES[dt.getDay()]} ${HOUR_LABELS[h]}` : HOUR_LABELS[h];
        return { ...d, dateLabel: label };
      });
  });
  const weeklyData = $derived.by(() => {
    if (dailyData.length <= 60) return dailyData;

    const dataMap = new Map<string, { week: string; filament: number; cost: number; prints: number }>();

    dailyData.forEach((day) => {
      const date = new Date(day.date + 'T00:00:00');
      const weekStart = new Date(date);
      weekStart.setDate(date.getDate() - date.getDay());
      const key = `${weekStart.getFullYear()}-${String(weekStart.getMonth() + 1).padStart(2, '0')}-${String(weekStart.getDate()).padStart(2, '0')}`;

      const existing = dataMap.get(key) || { week: key, filament: 0, cost: 0, prints: 0 };
      existing.filament += day.filament;
      existing.cost += day.cost;
      existing.prints += day.prints;
      dataMap.set(key, existing);
    });

    return Array.from(dataMap.values())
      .sort((a, b) => a.week.localeCompare(b.week))
      .map((d) => ({
        date: d.week,
        dateLabel: `Week of ${new Date(d.week + 'T00:00:00').toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}`,
        ...d,
      }));
  });
  const filamentTypeData = $derived.by(() => {
    const dataMap = new Map<string, number>();

    archives.forEach((archive) => {
      const type = archive.filament_type || 'Unknown';
      // Handle multiple types (e.g., "PLA, PETG")
      const types = type.split(', ');
      types.forEach((t) => {
        const grams = (archive.filament_used_grams || 0) / types.length;
        dataMap.set(t, (dataMap.get(t) || 0) + grams);
      });
    });

    return Array.from(dataMap.entries())
      .map(([name, value]) => ({ name, value: Math.round(value) }))
      .sort((a, b) => b.value - a.value);
  });
  const filamentTypePrintData = $derived.by(() => {
    const dataMap = new Map<string, number>();
    archives.forEach((archive) => {
      const type = archive.filament_type || 'Unknown';
      const types = type.split(', ');
      types.forEach((t) => {
        dataMap.set(t, (dataMap.get(t) || 0) + 1);
      });
    });
    return Array.from(dataMap.entries())
      .map(([name, value]) => ({ name, value }))
      .sort((a, b) => b.value - a.value);
  });
  const filamentTypeTimeData = $derived.by(() => {
    const dataMap = new Map<string, number>();
    archives.forEach((archive) => {
      const type = archive.filament_type || 'Unknown';
      const types = type.split(', ');
      const seconds = (archive.actual_time_seconds || archive.print_time_seconds || 0) / types.length;
      types.forEach((t) => {
        dataMap.set(t, (dataMap.get(t) || 0) + seconds);
      });
    });
    return Array.from(dataMap.entries())
      .map(([name, seconds]) => ({ name, value: Math.round((seconds / 3600) * 10) / 10 }))
      .sort((a, b) => b.value - a.value);
  });
  const filamentSuccessData = $derived.by(() => {
    const map = new Map<string, { completed: number; failed: number }>();
    archives.forEach((a) => {
      if (a.status !== 'completed' && a.status !== 'failed') return;
      const types = (a.filament_type || 'Unknown').split(', ');
      types.forEach((type) => {
        const entry = map.get(type) || { completed: 0, failed: 0 };
        if (a.status === 'completed') entry.completed++;
        else entry.failed++;
        map.set(type, entry);
      });
    });
    return Array.from(map.entries())
      .filter(([, v]) => v.completed + v.failed >= 2)
      .map(([name, v]) => {
        const total = v.completed + v.failed;
        const rate = Math.round((v.completed / total) * 100);
        return { name, rate, total };
      })
      .sort((a, b) => b.rate - a.rate);
  });
  const colorData = $derived.by(() => {
    const colorMap = new Map<string, { count: number; weight: number }>();

    archives.forEach((a) => {
      if (!a.filament_color) return;
      const colors = a.filament_color.split(',').map((c) => c.trim());
      const weightPerColor = (a.filament_used_grams || 0) / colors.length;

      colors.forEach((hex) => {
        const entry = colorMap.get(hex) || { count: 0, weight: 0 };
        entry.count++;
        entry.weight += weightPerColor;
        colorMap.set(hex, entry);
      });
    });

    return Array.from(colorMap.entries())
      .map(([hex, data]) => ({
        hex: /^[0-9a-f]{6,8}$/i.test(hex) ? '#' + hex : hex,
        value: colorMetric === 'prints' ? data.count : Math.round(data.weight),
      }))
      .sort((a, b) => b.value - a.value);
  });
  const spoolMaterialData = $derived.by(() => {
    if (spoolFallback?.status !== 'ready') return [];
    return Array.from(spoolFallback.gramsByMaterial.entries())
      .filter(([, grams]) => grams > 0)
      .map(([name, grams]) => ({ name, value: Math.round(grams) }))
      .sort((a, b) => b.value - a.value);
  });
  const totalFilament = $derived(archives.reduce((sum, a) => sum + (a.filament_used_grams || 0), 0));
  const filament = $derived(resolveFilamentGrams(totalFilament, spoolFallbackGrams(spoolFallback)));
  const weightByMaterial = $derived(filament?.fromSpool ? spoolMaterialData : filamentTypeData);
  const activeFilamentTypeData = $derived(
    filamentTypeMetric === 'weight'
      ? weightByMaterial
      : filamentTypeMetric === 'prints'
        ? filamentTypePrintData
        : filamentTypeTimeData,
  );
  const materialUntracked = $derived(
    filamentTypeMetric === 'weight' && filament === null && filamentTypeData.length > 0,
  );
  const materialFromSpool = $derived(filamentTypeMetric === 'weight' && filament?.fromSpool === true);
  const chartData = $derived(spanDays <= 7 && hourlyData.length > 0 ? hourlyData : weeklyData);
  const totalCost = $derived(archives.reduce((sum, a) => sum + (a.cost || 0), 0));
  const totalPrints = $derived(archives.reduce((sum, a) => sum + (a.quantity || 1), 0));
  const printerCount = $derived(new Set(archives.map((a) => a.printer_id).filter(Boolean)).size);
  const averageGrams = $derived(
    filament && !filament.fromSpool && totalPrints > 0 ? filament.grams / totalPrints : null,
  );
  const untrackedLabel = $derived(untrackedFilamentLabel(t, spoolFallback));
  const breakdownUntracked = $derived(filament?.fromSpool === true);
  const materialTotal = $derived(activeFilamentTypeData.reduce((sum, entry) => sum + entry.value, 0));
</script>

<div class="space-y-4">
  <div class="grid grid-cols-3 gap-2 max-[640px]:grid-cols-1">
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex items-center justify-between gap-2">
        <p class="text-sm text-bambu-gray leading-none">{t('stats.periodFilament')}</p>
        <p class="text-2xl font-bold text-white leading-none">
          {filament ? formatWeight(filament.grams) : untrackedLabel}
        </p>
      </div>
      <p class="text-xs text-bambu-gray">
        {printerCount}
        {t('nav.printers').toLowerCase()}
      </p>
      {#if filament?.fromSpool}
        <p class="text-xs text-bambu-gray">{t('stats.fromSpoolTracking')}</p>
      {/if}
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex items-center justify-between gap-2">
        <p class="text-sm text-bambu-gray leading-none">{t('stats.periodCost')}</p>
        <p class="text-2xl font-bold text-white leading-none">
          {currency}{totalCost.toFixed(2)}
        </p>
      </div>
      <p class="text-xs text-bambu-gray">
        {totalPrints}
        {t('common.prints')}
      </p>
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex items-center justify-between gap-2">
        <p class="text-sm text-bambu-gray leading-none">{t('stats.avgPerPrint')}</p>
        <p class="text-2xl font-bold text-white leading-none">
          {averageGrams !== null ? `${averageGrams.toFixed(0)}g` : untrackedLabel}
        </p>
      </div>
      <p class="text-xs text-bambu-gray">
        {currency}{totalPrints > 0 ? (totalCost / totalPrints).toFixed(2) : '0.00'}
        avg
      </p>
    </div>
  </div>
  {#if breakdownUntracked}
    <div class="bg-bambu-dark rounded-lg p-4">
      <h4 class="text-sm font-medium text-bambu-gray mb-4">{t('stats.usageOverTime')}</h4>
      <div class="h-[250px] flex items-center justify-center text-bambu-gray">{untrackedLabel}</div>
    </div>
  {:else}
    {#if chartData.length > 0}
      <div class="bg-bambu-dark rounded-lg p-4">
        <h4 class="text-sm font-medium text-bambu-gray mb-4">{t('stats.usageOverTime')}</h4>
        <UsageArea data={chartData} label={t('stats.usageOverTime')} />
      </div>
    {:else}
      <div class="bg-bambu-dark rounded-lg p-8 text-center text-bambu-gray">{t('stats.noPrintDataInRange')}</div>
    {/if}
  {/if}
  <div class="grid grid-cols-1 lg:grid-cols-3 gap-4">
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex flex-wrap gap-2 items-center justify-between mb-4">
        <h4 class="text-sm font-medium text-bambu-gray">{t('stats.byMaterial')}</h4>
        <MetricToggle
          label={t('stats.byMaterial')}
          value={filamentTypeMetric}
          onChange={(v) => (filamentTypeMetric = v)}
        />
      </div>
      {#if materialUntracked}
        <div class="h-[160px] flex items-center justify-center text-bambu-gray">{untrackedLabel}</div>
      {:else}
        {#if activeFilamentTypeData.length > 0}
          <div class="flex items-center gap-4">
            <Donut
              label={t('stats.byMaterial')}
              metric={filamentTypeMetric}
              data={activeFilamentTypeData.map((item, index) => ({
                ...item,
                color: COLORS[index % COLORS.length],
              }))}
            />
            <div class="flex-1 space-y-2 overflow-hidden">
              {#each activeFilamentTypeData as entry, index}
                {@const percent = materialTotal > 0 ? ((entry.value / materialTotal) * 100).toFixed(0) : 0}
                <div class="flex items-center gap-2 text-sm">
                  <div
                    class="w-3 h-3 rounded-sm flex-shrink-0"
                    style:background-color={COLORS[index % COLORS.length]}
                  ></div>
                  <span class="text-white truncate flex-1">{entry.name}</span>
                  <span class="text-bambu-gray flex-shrink-0">
                    {filamentTypeMetric === 'weight'
                      ? formatWeight(entry.value)
                      : filamentTypeMetric === 'time'
                        ? `${entry.value}h`
                        : entry.value}
                    ·
                    {percent}%
                  </span>
                </div>
              {/each}
            </div>
          </div>
        {:else}
          <div class="h-[160px] flex items-center justify-center text-bambu-gray">{t('stats.noFilamentData')}</div>
        {/if}
      {/if}
      {#if materialFromSpool}
        <p class="text-xs text-bambu-gray mt-3">{t('stats.fromSpoolTracking')}</p>
      {/if}
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <h4 class="text-sm font-medium text-bambu-gray mb-4">{t('stats.filamentSuccess')}</h4>
      {#if filamentSuccessData.length > 0}
        <div class="space-y-1.5">
          {#each filamentSuccessData as d (d.name)}
            <div class="flex items-center gap-2 text-sm">
              <span class="text-white truncate w-20 flex-shrink-0">{d.name}</span>
              <div class="flex-1 h-1.5 bg-bambu-dark-secondary rounded-full">
                <div
                  class={`h-full rounded-full transition-all ${
                    d.rate >= 90 ? 'bg-status-ok' : d.rate >= 70 ? 'bg-status-warning' : 'bg-status-error'
                  }`}
                  style:width={`${d.rate}%`}
                ></div>
              </div>
              <span
                class={`font-medium flex-shrink-0 tabular-nums ${
                  d.rate >= 90 ? 'text-status-ok' : d.rate >= 70 ? 'text-status-warning' : 'text-status-error'
                }`}
              >
                {d.rate}%
              </span>
              <span class="text-bambu-gray flex-shrink-0 text-xs">
                (
                {d.total}
                )
              </span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="h-[160px] flex items-center justify-center text-bambu-gray">{t('stats.noArchiveData')}</div>
      {/if}
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex flex-wrap gap-2 items-center justify-between mb-4">
        <h4 class="text-sm font-medium text-bambu-gray">{t('stats.colorDistribution')}</h4>
        <MetricToggle
          label={t('stats.colorDistribution')}
          value={colorMetric}
          onChange={(v) => (colorMetric = v)}
          exclude={['time']}
        />
      </div>
      {#if colorMetric === 'weight' && breakdownUntracked}
        <div class="h-[160px] flex items-center justify-center text-bambu-gray">{untrackedLabel}</div>
      {:else}
        {#if colorData.length > 0}
          {@const colorTotal = colorData.reduce((sum, e) => sum + e.value, 0)}
          <div>
            <div
              class="relative mx-auto flex justify-center [&>svg]:max-w-full"
              style:width={160 + 'px'}
              style:height={160 + 'px'}
            >
              <Donut
                label={t('stats.colorDistribution')}
                metric={colorMetric}
                data={colorData.map((item) => ({ name: item.hex, color: item.hex, value: item.value }))}
              />
              <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
                <span class="text-lg font-bold text-white">
                  {colorMetric === 'weight' ? formatWeight(colorTotal) : colorTotal}
                </span>
                <span class="text-[10px] text-bambu-gray">
                  {colorData.length}
                  {colorData.length === 1 ? 'color' : 'colors'}
                </span>
              </div>
            </div>
            <div class="grid grid-cols-2 gap-x-3 gap-y-1 mt-2">
              {#each colorData.slice(0, 8) as entry}
                {@const percent = colorTotal > 0 ? ((entry.value / colorTotal) * 100).toFixed(0) : 0}
                <div class="flex items-center gap-1.5 text-xs min-w-0">
                  <div
                    class="w-2.5 h-2.5 rounded-full flex-shrink-0 border border-black/20"
                    style:background-color={entry.hex}
                  ></div>
                  <span class="text-bambu-gray truncate">
                    {percent}%
                  </span>
                </div>
              {/each}
            </div>
            {#if colorData.length > 8}
              <p class="text-[10px] text-bambu-gray mt-1 text-center">
                +
                {colorData.length - 8}
                more
              </p>
            {/if}
          </div>
        {:else}
          <div class="h-[160px] flex items-center justify-center text-bambu-gray">{t('stats.noColorData')}</div>
        {/if}
      {/if}
    </div>
  </div>
</div>
