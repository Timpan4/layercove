<script lang="ts">
  import { formatWeight } from '../../../utils/weight';
  import type { Metric } from './metrics';

  let {
    data,
    metric,
    label,
  }: {
    data: { name: string; value: number; color: string }[];
    metric: Metric;
    label: string;
  } = $props();

  const segments = $derived.by(() => {
    const total = data.reduce((sum, item) => sum + item.value, 0);
    let offset = 0;
    return data.map((item) => {
      const percent = total ? (item.value / total) * 100 : 0;
      const start = offset;
      offset += percent;
      return { ...item, percent, start };
    });
  });
</script>

<svg viewBox="0 0 160 160" class="w-40 max-w-[48%] shrink-0 only:max-w-full" role="img" aria-label={label}>
  {#each segments as segment}
    {@const value =
      metric === 'weight' ? formatWeight(segment.value) : segment.value + (metric === 'time' ? 'h' : '')}
    <circle
      cx="80"
      cy="80"
      r="57"
      fill="none"
      stroke={segment.color}
      stroke-width="26"
      pathLength="100"
      stroke-dasharray={Math.max(segment.percent * 0.96, segment.percent - 0.5) + ' 100'}
      stroke-dashoffset={-segment.start}
      transform="rotate(-90 80 80)"
    >
      <title>{segment.name} · {value} · {Math.round(segment.percent)}%</title>
    </circle>
  {/each}
</svg>
