<script lang="ts">
  import { type ArchiveSlim } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import MetricToggle from './MetricToggle.svelte';
  import Bars from './Bars.svelte';
  import { type Metric, HOUR_LABELS } from './metrics';
  import { parseUTCDate } from '../../../utils/date';
  import { formatWeight } from '../../../utils/weight';
  const t = $derived($translate);

  const DAY_LABELS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const DURATION_BUCKETS = [
    { key: '<30m', max: 1800 },
    { key: '30m-1h', max: 3600 },
    { key: '1-2h', max: 7200 },
    { key: '2-4h', max: 14400 },
    { key: '4-8h', max: 28800 },
    { key: '8-12h', max: 43200 },
    { key: '12-24h', max: 86400 },
    { key: '24h+', max: Infinity },
  ];
  let {
    stats,
    archives,
    printerMap,
  }: {
    stats: { prints_by_printer: Record<string, number> } | undefined;
    archives: ArchiveSlim[];
    printerMap: Map<string, string>;
  } = $props();
  let printerMetric = $state<Metric>('weight');
  let habitsMetric = $state<Metric>('weight');
  const printerData = $derived.by(() => {
    const map = new Map<string, { prints: number; weight: number; time: number }>();
    if (stats?.prints_by_printer) {
      Object.entries(stats.prints_by_printer).forEach(([id, count]) => {
        const entry = map.get(id) || { prints: 0, weight: 0, time: 0 };
        entry.prints = count;
        map.set(id, entry);
      });
    }
    archives.forEach((a) => {
      if (!a.printer_id) return;
      const id = String(a.printer_id);
      const entry = map.get(id) || { prints: 0, weight: 0, time: 0 };
      entry.weight += a.filament_used_grams || 0;
      entry.time += a.actual_time_seconds || a.print_time_seconds || 0;
      if (!stats?.prints_by_printer) entry.prints++;
      map.set(id, entry);
    });
    return Array.from(map.entries())
      .map(([id, v]) => ({
        name: printerMap.get(id) || `${t('common.printer')} ${id}`,
        value:
          printerMetric === 'prints'
            ? v.prints
            : printerMetric === 'weight'
              ? Math.round(v.weight)
              : Math.round((v.time / 3600) * 10) / 10,
      }))
      .sort((a, b) => b.value - a.value);
  });
  const hourlyData = $derived.by(() => {
    const hours = Array.from({ length: 24 }, (_, i) => ({
      hour: i,
      label: HOUR_LABELS[i],
      total: 0,
      failures: 0,
    }));

    archives.forEach((a) => {
      if (!a.started_at) return;
      const date = parseUTCDate(a.started_at);
      if (!date) return;
      const h = date.getHours();
      hours[h].total++;
      if (a.status === 'failed') {
        hours[h].failures++;
      }
    });

    return hours;
  });
  const durationData = $derived.by(() => {
    const counts = DURATION_BUCKETS.map((b) => ({ name: b.key, count: 0 }));
    archives.forEach((a) => {
      const seconds = a.actual_time_seconds || a.print_time_seconds;
      if (!seconds || seconds <= 0) return;
      for (let i = 0; i < DURATION_BUCKETS.length; i++) {
        if (seconds <= DURATION_BUCKETS[i].max) {
          counts[i].count++;
          break;
        }
      }
    });
    return counts;
  });
  const habitsData = $derived.by(() => {
    const dayValues = [0, 0, 0, 0, 0, 0, 0];
    const weeksSet = new Set<string>();
    archives.forEach((a) => {
      const date = parseUTCDate(a.created_at) || new Date(a.created_at);
      let day = date.getDay() - 1;
      if (day < 0) day = 6;
      if (habitsMetric === 'prints') dayValues[day]++;
      else if (habitsMetric === 'weight') dayValues[day] += a.filament_used_grams || 0;
      else dayValues[day] += (a.actual_time_seconds || a.print_time_seconds || 0) / 3600;
      const weekStart = new Date(date);
      weekStart.setDate(date.getDate() - ((date.getDay() + 6) % 7));
      weeksSet.add(
        `${weekStart.getFullYear()}-${String(weekStart.getMonth() + 1).padStart(2, '0')}-${String(weekStart.getDate()).padStart(2, '0')}`,
      );
    });
    const numWeeks = Math.max(weeksSet.size, 1);
    return DAY_LABELS.map((name, i) => ({
      name,
      avg: Math.round((dayValues[i] / numWeeks) * 10) / 10,
    }));
  });
  const metricStyle = (m: Metric) => ({
    unit: m === 'weight' ? 'g' : m === 'time' ? 'h' : '',
    color: m === 'weight' ? '#00ae42' : m === 'time' ? '#3b82f6' : '#f59e0b',
  });
  const ps = $derived(metricStyle(printerMetric));
  const pLabel = $derived(
    printerMetric === 'weight'
      ? t('stats.filamentByWeight')
      : printerMetric === 'time'
        ? t('stats.hours')
        : t('common.prints'),
  );
  const hs = $derived(metricStyle(habitsMetric));
  const hLabel = $derived(
    habitsMetric === 'weight'
      ? t('stats.avgWeight')
      : habitsMetric === 'time'
        ? t('stats.avgTime')
        : t('stats.avgPrints'),
  );
</script>

<div class="space-y-4">
  <div class="bg-bambu-dark rounded-lg p-4">
    <div class="flex flex-wrap gap-2 items-center justify-between mb-3">
      <h4 class="text-sm font-medium text-bambu-gray">{t('stats.printsByPrinter')}</h4>
      <MetricToggle
        label={t('stats.printsByPrinter')}
        value={printerMetric}
        onChange={(v) => (printerMetric = v)}
      />
    </div>
    {#if printerData.length > 0}
      <div class="grid gap-3 items-center min-h-[140px]" role="figure" aria-label={pLabel}>
        {#each printerData as entry}
          {@const value = printerMetric === 'weight' ? formatWeight(entry.value) : entry.value + ps.unit}
          <div
            class="flex items-center gap-2 text-xs text-bambu-gray h-8"
            title={entry.name + ' · ' + pLabel + ' ' + value}
          >
            <span class="w-24 shrink-0 text-right truncate">{entry.name}</span>
            <div class="flex-1 h-full border-l border-bambu-gray/40">
              <div
                class="rounded-r h-full"
                style:width={(entry.value / Math.max(1, printerData[0].value)) * 100 + '%'}
                style:background-color={ps.color}
              ></div>
            </div>
            <span>{value}</span>
          </div>
        {/each}
      </div>
    {:else}
      <p class="text-bambu-gray text-center py-4">{t('stats.noPrinterData')}</p>
    {/if}
  </div>
  <div class="grid grid-cols-1 lg:grid-cols-3 gap-4">
    <div class="bg-bambu-dark rounded-lg p-4">
      <h4 class="text-sm font-medium text-bambu-gray mb-3">{t('stats.printDuration')}</h4>
      {#if archives.length > 0}
        <Bars
          data={durationData.map((row) => ({ name: row.name, value: row.count }))}
          label={t('common.prints')}
        />
      {:else}
        <p class="text-bambu-gray text-center py-4">{t('stats.noArchiveData')}</p>
      {/if}
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <div class="flex flex-wrap gap-2 items-center justify-between mb-3">
        <h4 class="text-sm font-medium text-bambu-gray">{t('stats.printHabits')}</h4>
        <MetricToggle label={t('stats.printHabits')} value={habitsMetric} onChange={(v) => (habitsMetric = v)} />
      </div>
      {#if archives.length > 0}
        <Bars
          data={habitsData.map((row) => ({ name: row.name, value: row.avg }))}
          label={hLabel}
          color={hs.color}
          unit={hs.unit}
        />
      {:else}
        <p class="text-bambu-gray text-center py-4">{t('stats.noArchiveData')}</p>
      {/if}
    </div>
    <div class="bg-bambu-dark rounded-lg p-4">
      <h4 class="text-sm font-medium text-bambu-gray mb-3">{t('stats.printTimeOfDay')}</h4>
      {#if archives.length > 0}
        <Bars
          data={hourlyData.map((row) => ({ name: row.label, value: row.total, secondary: row.failures }))}
          label={t('stats.totalPrints')}
          secondaryLabel={t('stats.failed')}
        />
      {:else}
        <p class="text-bambu-gray text-center py-4">{t('stats.noArchiveData')}</p>
      {/if}
    </div>
  </div>
</div>
