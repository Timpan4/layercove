<script lang="ts">
  let {
    data,
    label,
  }: {
    data: { dateLabel: string; filament: number }[];
    label: string;
  } = $props();

  const maximum = $derived(data.reduce((max, item) => Math.max(max, item.filament), 1));
  const points = $derived(
    data.map((item, index) => ({
      ...item,
      x: data.length === 1 ? 50 : (index * 100) / (data.length - 1),
      y: 100 - (item.filament / maximum) * 100,
    })),
  );
  const line = $derived(points.map((p) => p.x + ',' + p.y).join(' '));
  let width = $state(0);
  const stride = $derived(Math.max(1, Math.ceil((data.length * 90) / Math.max(width, 1))));
</script>

<div class="h-[250px] flex gap-2 text-xs text-bambu-gray" role="figure" aria-label={label}>
  <div class="flex flex-col justify-between text-right pb-6">
    {#each [1, 0.75, 0.5, 0.25, 0] as scale}
      <span>{Math.round(maximum * scale)}g</span>
    {/each}
  </div>
  <div class="relative flex-1 min-w-0 mt-2 mb-7 mr-3" bind:clientWidth={width}>
    <svg
      viewBox="0 0 100 100"
      preserveAspectRatio="none"
      class="absolute inset-0 w-full h-full overflow-visible"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="colorFilament" x1="0" y1="0" x2="0" y2="1">
          <stop offset="5%" stop-color="#00ae42" stop-opacity={0.3}></stop>
          <stop offset="95%" stop-color="#00ae42" stop-opacity={0}></stop>
        </linearGradient>
      </defs>
      {#each [0, 25, 50, 75, 100] as y}
        <line
          x1="0"
          y1={y}
          x2="100"
          y2={y}
          stroke="currentColor"
          opacity=".3"
          stroke-dasharray="3 3"
          vector-effect="non-scaling-stroke"
        />
      {/each}
      <polygon points={'0,100 ' + line + ' 100,100'} fill="url(#colorFilament)" />
      <polyline points={line} fill="none" stroke="#00ae42" stroke-width="2" vector-effect="non-scaling-stroke" />
    </svg>
    {#each points as point, index}
      {@const detail = point.dateLabel + ' · ' + Math.round(point.filament) + 'g'}
      <div
        class="absolute inset-y-0 -translate-x-1/2 group hover:bg-bambu-gray/10"
        style:left={point.x + '%'}
        style:width={Math.min(32, width / data.length) + 'px'}
        title={detail}
      >
        <span class="sr-only">{detail}</span>
        <span
          class="absolute left-1/2 -translate-x-1/2 -translate-y-1/2 size-2 rounded-full bg-bambu-green group-hover:opacity-100"
          class:opacity-0={data.length > 50}
          style:top={point.y + '%'}
        ></span>
      </div>
      {#if index % stride === 0}
        <span
          class="absolute top-full mt-2 whitespace-nowrap"
          style:left={point.x + '%'}
          style:transform={'translateX(-' + point.x + '%)'}
        >
          {point.dateLabel}
        </span>
      {/if}
    {/each}
  </div>
</div>
