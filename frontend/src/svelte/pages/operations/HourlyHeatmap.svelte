<script lang="ts">
  import { HOUR_LABELS } from './metrics';
  import { parseUTCDate } from '../../../utils/date';

  let { printDates, dateFrom, dateTo }: { printDates: string[]; dateFrom: string; dateTo: string } = $props();
  const { days, hourlyCounts, maxCount } = $derived.by(() => {
    const start = new Date(dateFrom + 'T00:00:00');
    const end = new Date(dateTo + 'T00:00:00');
    const days: { key: string; label: string }[] = [];
    const fmtLocal = (d: Date) =>
      `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    const current = new Date(start);
    while (current <= end) {
      days.push({
        key: fmtLocal(current),
        label: current.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' }),
      });
      current.setDate(current.getDate() + 1);
    }

    // Count prints per (day, hour)
    const counts: Record<string, number> = {};
    let max = 0;
    printDates.forEach((d) => {
      const date = parseUTCDate(d);
      if (!date) return;
      const dayKey = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
      const k = `${dayKey}-${date.getHours()}`;
      counts[k] = (counts[k] || 0) + 1;
      if (counts[k] > max) max = counts[k];
    });

    return { days, hourlyCounts: counts, maxCount: Math.max(1, max) };
  });
  const getColor = (count: number) => {
    if (count === 0) return 'bg-bambu-dark';
    const intensity = count / maxCount;
    if (intensity <= 0.25) return 'bg-bambu-green/30';
    if (intensity <= 0.5) return 'bg-bambu-green/50';
    if (intensity <= 0.75) return 'bg-bambu-green/75';
    return 'bg-bambu-green';
  };
  const cellSize = 20;
  const gap = 2;
  const dayLabelWidth = 80;
</script>

<div class="w-full overflow-x-auto">
  <div class="inline-flex flex-col" style:gap={gap + 'px'}>
    <div class="flex" style:gap={gap + 'px'} style:margin-left={dayLabelWidth + 4 + 'px'}>
      {#each HOUR_LABELS as label, i}
        <div
          class="text-bambu-gray text-[10px] text-center"
          style:width={cellSize + 'px'}
          style:visibility={i % 2 === 0 ? 'visible' : 'hidden'}
        >
          {label}
        </div>
      {/each}
    </div>
    {#each days as day (day.key)}
      <div class="flex items-center" style:gap={gap + 'px'}>
        <div class="text-bambu-gray text-[10px] flex-shrink-0 truncate" style:width={dayLabelWidth + 'px'}>
          {day.label}
        </div>
        {#each HOUR_LABELS as hourLabel, hour}
          {@const count = hourlyCounts[day.key + '-' + hour] || 0}
          <div
            class={`rounded-sm ${getColor(count)}`}
            style:width={cellSize + 'px'}
            style:height={cellSize + 'px'}
            title={`${day.label} ${hourLabel}: ${count} print${count !== 1 ? 's' : ''}`}
          ></div>
        {/each}
      </div>
    {/each}
  </div>
  <div class="flex items-center gap-2 mt-3 text-bambu-gray text-xs">
    <span>Less</span>
    <div class="flex" style:gap={gap + 'px'}>
      <div class="rounded-sm bg-bambu-dark" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
      <div class="rounded-sm bg-bambu-green/30" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
      <div class="rounded-sm bg-bambu-green/50" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
      <div class="rounded-sm bg-bambu-green/75" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
      <div class="rounded-sm bg-bambu-green" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
    </div>
    <span>More</span>
  </div>
</div>
