<script lang="ts">
  import { t } from '../../i18n';
  import { applyTimeFormat, type TimeFormat } from '../../../utils/date';

  type Point = { time: number; value: number | null; target?: number | null };
  let {
    points,
    start,
    end,
    label,
    unit,
    color,
    targetColor,
    thresholds,
    hours,
    timeFormat,
    axisColor,
  }: {
    points: Point[];
    start: number;
    end: number;
    label: string;
    unit: string;
    color: string;
    targetColor?: string;
    thresholds?: [number, number];
    hours: number;
    timeFormat: TimeFormat;
    axisColor: string;
  } = $props();

  let width = $state(600);
  let cursor = $state<number | null>(null);
  const left = 56;
  const right = $derived(Math.max(width - 28, left + 10));
  const top = 14;
  const bottom = 236;
  const range = $derived.by(() => {
    if (unit === '%') return { min: 0, max: 100 };
    let min = Infinity;
    let max = -Infinity;
    for (const point of points) {
      for (const value of [point.value, point.target]) {
        if (value == null || !Number.isFinite(value)) continue;
        min = Math.min(min, value);
        max = Math.max(max, value);
      }
    }
    if (!Number.isFinite(min)) return { min: 0, max: 1 };
    const pad = Math.max(1, (max - min) * 0.05);
    return { min: Math.floor(min - pad), max: Math.ceil(max + pad) };
  });
  const x = (time: number) => left + ((time - start) / Math.max(1, end - start)) * (right - left);
  const y = (value: number) => bottom - ((value - range.min) / (range.max - range.min)) * (bottom - top);
  function segments(key: 'value' | 'target') {
    const result: { x: number; y: number }[][] = [];
    let segment: (typeof result)[number] | undefined;
    for (const point of points) {
      const value = point[key];
      if (value == null || !Number.isFinite(value)) {
        segment = undefined;
        continue;
      }
      if (!segment) {
        segment = [];
        result.push(segment);
      }
      segment.push({ x: x(point.time), y: y(value) });
    }
    return result;
  }
  const lines = $derived([
    { color, segments: segments('value'), dashed: false },
    ...(targetColor ? [{ color: targetColor, segments: segments('target'), dashed: true }] : []),
  ]);
  const ticks = $derived(Math.max(2, Math.floor((right - left) / 86)));
  const active = $derived.by(() => {
    if (cursor === null) return;
    let closest: Point | undefined;
    for (const point of points) {
      if (!closest || Math.abs(x(point.time) - cursor) < Math.abs(x(closest.time) - cursor)) closest = point;
    }
    return closest;
  });
  function tickLabel(time: number) {
    const date = new Date(time);
    return hours > 24
      ? date.toLocaleDateString([], { day: 'numeric', month: 'short' })
      : date.toLocaleTimeString([], applyTimeFormat({ hour: '2-digit', minute: '2-digit' }, timeFormat));
  }
</script>

<div class="relative" bind:clientWidth={width}>
  <svg
    width="100%"
    height="270"
    role="img"
    aria-label={label}
    onpointermove={(event) => (cursor = event.clientX - event.currentTarget.getBoundingClientRect().left)}
    onpointerleave={() => (cursor = null)}
  >
    {#each [0, 1, 2, 3, 4] as index}
      {@const value = range.min + ((range.max - range.min) * index) / 4}
      <line
        x1={left}
        x2={right}
        y1={y(value)}
        y2={y(value)}
        stroke="var(--border-color)"
        stroke-dasharray="3 3"
      />
      <text x={left - 6} y={y(value) + 4} text-anchor="end" fill={axisColor} font-size="12">
        {Number(value.toFixed(1))}{unit}
      </text>
    {/each}
    {#each Array(ticks) as _, index}
      {@const time = start + ((end - start) * index) / (ticks - 1)}
      <line
        x1={x(time)}
        x2={x(time)}
        y1={top}
        y2={bottom}
        stroke="var(--border-color)"
        stroke-dasharray="3 3"
      />
      <text x={x(time)} y={bottom + 20} text-anchor="middle" fill={axisColor} font-size="12">
        {tickLabel(time)}
      </text>
    {/each}
    {#each thresholds ?? [] as threshold, index}
      {@const stroke = index ? '#d4a017' : '#22a352'}
      {#if threshold >= range.min && threshold <= range.max}
        <line x1={left} x2={right} y1={y(threshold)} y2={y(threshold)} {stroke} stroke-dasharray="5 5" />
        <text x={right - 8} y={y(threshold) - 4} fill={stroke} font-size="10" text-anchor="end">
          {index ? $t('printers.wifiSignal.fair') : $t('printers.wifiSignal.good')}
        </text>
      {/if}
    {/each}
    {#each lines as line}
      {#each line.segments as segment}
        {#if segment.length === 1}
          <circle cx={segment[0].x} cy={segment[0].y} r="3" fill={line.color} />
        {:else}
          <polyline points={segment.map((p) => p.x + ',' + p.y).join(' ')} fill="none"
            stroke={line.color} stroke-dasharray={line.dashed ? '5 5' : undefined} stroke-width="2" />
        {/if}
      {/each}
    {/each}
    {#if active}
      <line x1={x(active.time)} x2={x(active.time)} y1={top} y2={bottom} stroke={axisColor} />
      {#if active.value != null}<circle cx={x(active.time)} cy={y(active.value)} r="4" fill={color} />{/if}
    {/if}
  </svg>
  <div class="flex justify-center gap-4 text-sm">
    <span style:color>━ {label}</span>
    {#if targetColor}<span style:color={targetColor}>┄ {$t('common.target', 'Target')}</span>{/if}
  </div>
  {#if active}
    <div
      class="absolute top-5 pointer-events-none rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary p-3 text-xs"
      style:left={Math.min(Math.max(0, width - 190), x(active.time) + 10) + 'px'}
    >
      {new Date(active.time).toLocaleString(
        undefined,
        applyTimeFormat(
          { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' },
          timeFormat,
        ),
      )}
      <p style:color>{label} {active.value ?? '—'}{unit}</p>
      {#if targetColor}<p style:color={targetColor}>
          {$t('common.target', 'Target')}
          {active.target ?? '—'}{unit}
        </p>{/if}
    </div>
  {/if}
</div>
