<script lang="ts">
  import { t } from '../../i18n';

  interface Series {
    key: string;
    label: string;
    color: string;
    rop: number;
  }
  interface Row {
    [key: string]: string | number | boolean | undefined;
  }
  let {
    rows,
    series,
    safety = 0,
    outage = null,
    arrival,
    quantity,
  }: {
    rows: Row[];
    series: Series[];
    safety?: number;
    outage?: number | null;
    arrival?: number;
    quantity?: number;
  } = $props();

  const chartId = $props.id();
  let width = $state(600);
  let hover = $state<number | null>(null);
  const height = $derived(arrival === undefined ? 184 : 180);
  const left = 48;
  const bottom = $derived(height - 22);
  const span = $derived(Math.max(1, width - left - 12));
  const days = $derived(Math.max(1, Number(rows.at(-1)?.day ?? rows.length - 1)));
  const max = $derived.by(() => {
    let peak = Math.max(1, safety);
    for (const line of series) {
      peak = Math.max(peak, line.rop);
      for (const row of rows) peak = Math.max(peak, Number(row[line.key] ?? 0));
    }
    return Math.ceil(peak / 4) * 4;
  });
  const x = (day: number) => left + (day * span) / days;
  const y = (value: number) => bottom - (value * (bottom - 16)) / max;
  const weight = (grams: number) =>
    grams < 1000 ? Math.round(grams) + 'g' : (grams / 1000).toFixed(1) + 'kg';
  const ticks = $derived(Math.max(1, Math.min(days, Math.floor(span / 90))));
  const selected = $derived(hover === null ? undefined : rows[hover]);
  function locate(e: PointerEvent & { currentTarget: SVGSVGElement }) {
    const day = Math.max(
      0,
      Math.min(
        days,
        Math.round(((e.clientX - e.currentTarget.getBoundingClientRect().left - left) * days) / span),
      ),
    );
    // Two entries on delivery day draw the vertical step at the same x.
    hover = rows.findIndex((row) => row.day === day);
    if (rows[hover + 1]?.day === day) hover++;
  }
</script>

<div class="relative w-full" bind:clientWidth={width}>
  <svg
    class="block w-full overflow-visible text-bambu-gray"
    {height}
    role="img"
    aria-label={$t('forecast.chartTitle')}
    onpointermove={locate}
    onpointerleave={() => (hover = null)}
  >
    {#each [0, 1, 2, 3, 4] as step}
      {@const value = (max * step) / 4}
      <line
        x1={left}
        x2={left + span}
        y1={y(value)}
        y2={y(value)}
        stroke="currentColor"
        stroke-opacity=".28"
        stroke-dasharray="3 3"
      />
      <text x={left - 6} y={y(value) + 3} font-size="10" text-anchor="end" fill="currentColor"
        >{weight(value)}</text
      >
    {/each}
    {#each Array.from({ length: ticks + 1 }, (_, i) => Math.round((i * days) / ticks)) as day}
      <text
        x={x(day)}
        y={bottom + 15}
        text-anchor={day === days ? 'end' : 'middle'}
        fill="currentColor"
        font-size="10">{rows.find((r) => r.day === day)?.label ?? ''}</text
      >
    {/each}
    {#each series as line, i (line.key)}
      {@const points = rows
        .map((row, index) => x(Number(row.day ?? index)) + ',' + y(Number(row[line.key] ?? 0)))
        .join(' ')}
      <defs>
        <linearGradient id="{chartId}-{i}" x1="0" x2="0" y1="0" y2="1">
          <stop offset="0%" stop-color={line.color} stop-opacity=".26" />
          <stop offset="100%" stop-color={line.color} stop-opacity=".02" />
        </linearGradient>
      </defs>
      <polygon points="{left},{bottom} {points} {left + span},{bottom}" fill="url(#{chartId}-{i})" />
      <polyline {points} stroke={line.color} stroke-width="2" fill="none" />
      {#if line.rop > 0}
        <line
          x1={left}
          x2={left + span}
          y1={y(line.rop)}
          y2={y(line.rop)}
          stroke={arrival === undefined ? line.color : '#f59e0b'}
          stroke-dasharray="5 3"
          stroke-opacity=".75"
        />
      {/if}
    {/each}
    {#if safety > 0}
      <line
        x1={left}
        x2={left + span}
        y1={y(safety)}
        y2={y(safety)}
        stroke="currentColor"
        stroke-dasharray="3 3"
      />
    {/if}
    {#if arrival !== undefined && arrival <= days}
      <line x1={x(arrival)} x2={x(arrival)} y1="16" y2={bottom} stroke="#3b82f6" stroke-dasharray="4 3" />
      <text
        x={x(arrival)}
        y="12"
        font-size="10"
        text-anchor={arrival > days / 2 ? 'end' : 'start'}
        fill="#3b82f6">+{weight(quantity ?? 0)} (d{arrival})</text
      >
    {/if}
    {#if outage !== null && outage >= 0 && outage <= days}
      <line x1={x(outage)} x2={x(outage)} y1="16" y2={bottom} stroke="#ef4444" />
    {/if}
    {#if selected}
      <line
        x1={x(Number(selected.day))}
        x2={x(Number(selected.day))}
        y1="16"
        y2={bottom}
        stroke="currentColor"
      />
    {/if}
  </svg>
  {#if selected}
    <div
      class="pointer-events-none absolute top-0 rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary p-2 text-xs text-white"
      class:right-2={Number(selected.day) < days / 2}
      class:left-14={Number(selected.day) >= days / 2}
    >
      <strong>{selected.label}</strong>
      {#each series as line}
        <div>
          <span style:color={line.color}>{line.label}</span>
          {weight(Number(selected[line.key] ?? 0))}
        </div>
      {/each}
    </div>
  {/if}
  {#if arrival === undefined}
    <div class="flex flex-wrap justify-center gap-3 text-xs text-bambu-gray">
      {#each series as line}
        <span
          ><span class="mr-1 inline-block w-2 h-2 rounded-full" style:background={line.color}
          ></span>{line.label}</span
        >
      {/each}
    </div>
  {/if}
</div>
