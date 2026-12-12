<script lang="ts">
  import { Heater, Thermometer } from '@lucide/svelte';
  import { t } from '../../../i18n';
  import type { HeaterSeries } from '../../../../api/client';
  import { parseUTCDate } from '../../../../utils/date';
  import type { Cursor } from './overview';
  const id = $props.id();
  let { series, end, minutes, label, current, target, bed, cursor }: {
    series?: HeaterSeries; end: number; minutes: number; label: string;
    current?: number; target?: number; bed: boolean; cursor: Cursor;
  } = $props();
  const duration = $derived(minutes * 60000);
  const graph = $derived.by(() => {
    if (!series?.data?.length || !duration) return;
    const points = series.data.flatMap(({ recorded_at, value }) => {
      const ms = parseUTCDate(recorded_at)?.getTime();
      if (!ms || value == null || !Number.isFinite(value) || ms < end - duration || ms > end) return [];
      return [{ ms, value, x: (ms - end + duration) / duration * 180 }];
    });
    if (points.length < 2) return;
    const values = points.map(p => p.value);
    const low = Math.min(...values) - 0.6;
    const high = Math.max(...values) + 0.6;
    const y = (v: number) => 32 - 29 * (v - low) / (high - low);
    const line = points.map(p => `${p.x.toFixed(2)},${y(p.value).toFixed(2)}`).join(' ');
    return { points, line, y, low, high, last: points[points.length - 1] };
  });
  const points = $derived(graph?.points);
  const index = $derived.by(() => {
    const time = cursor.time;
    if (!points || time == null) return (points?.length ?? 1) - 1;
    return points.reduce((closest, p, i) => Math.abs(time - p.ms) < Math.abs(time - points[closest].ms) ? i : closest, 0);
  });
  const selected = $derived(points?.[index]);
  const hover = $derived(cursor.time != null && selected && Math.abs(selected.ms - cursor.time) <= 90000);
  const stamp = $derived(selected && new Date(selected.ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false }));
  function point(event: PointerEvent & { currentTarget: HTMLElement }) {
    const rect = event.currentTarget.getBoundingClientRect();
    cursor.move(end - duration + (event.clientX - rect.left) / rect.width * duration);
  }
  function keydown(event: KeyboardEvent) {
    if (!points) return;
    const last = points.length - 1;
    switch (event.key) {
      case 'ArrowLeft': case 'ArrowDown': cursor.move(points[Math.max(index - 1, 0)].ms); break;
      case 'ArrowRight': case 'ArrowUp': cursor.move(points[Math.min(index + 1, last)].ms); break;
      case 'Home': cursor.move(points[0].ms); break;
      case 'End': cursor.move(points[last].ms); break;
      case 'Escape': cursor.move(null); break;
      default: return;
    }
    event.preventDefault();
  }
</script>

<div class="po-heat" class:po-bed={bed}>
  <div class="po-reading">
    <span>{#if bed}<Heater />{:else}<Thermometer />{/if}{label}</span>
    <b>{#if hover && selected}{selected.value.toFixed(1)}° <em>{stamp}</em>{:else}
      <span>{current == null ? '—' : `${Math.round(current)}°`}</span>
      {#if current != null && target != null && target > 0}<em> / {Math.round(target)}°</em>{/if}
    {/if}</b>
  </div>
  {#if graph && selected}
    <div class="po-plot" role="slider" tabindex="0" aria-label={$t('overview.historyFor', '{{label}} history', { label })}
      aria-valuemin={0} aria-valuemax={graph.points.length - 1} aria-valuenow={index}
      aria-valuetext={`${selected.value.toFixed(1)}°C · ${stamp}`}
      onpointermove={point} onpointerdown={point} onpointerleave={event => { if (event.pointerType === 'mouse') cursor.move(null); }}
      onblur={() => cursor.move(null)} onkeydown={keydown}>
      <svg viewBox="-2 0 184 35" preserveAspectRatio="none" aria-hidden="true">
        <defs><linearGradient {id} x2="0" y2="1">
          <stop stop-color="currentColor" stop-opacity=".24" /><stop offset="1" stop-color="currentColor" stop-opacity="0" />
        </linearGradient></defs>
        {#if target != null && target > graph.low && target < graph.high}
          <path d={`M0 ${graph.y(target)}H180`} stroke="currentColor" opacity=".5" stroke-dasharray="3 3" />
        {/if}
        <polygon points={`${graph.points[0].x},35 ${graph.line} ${graph.last.x},35`} fill={`url(#${id})`} />
        <polyline points={graph.line} fill="none" stroke="currentColor" stroke-linejoin="round" stroke-width="1.6" vector-effect="non-scaling-stroke" />
        {#if hover}<path d={`M${selected.x} 0v35`} stroke="currentColor" stroke-dasharray="2 2" />{/if}
        <circle cx={hover ? selected.x : graph.last.x} cy={graph.y(hover ? selected.value : graph.last.value)} r="2.4" fill="currentColor" />
      </svg>
    </div>
  {/if}
</div>
