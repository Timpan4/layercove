<script lang="ts">
  let {
    data,
    label,
    unit = '',
    color = '#00ae42',
    secondaryLabel,
  }: {
    data: { name: string; value: number; secondary?: number }[];
    label: string;
    unit?: string;
    color?: string;
    secondaryLabel?: string;
  } = $props();

  let maximum = $derived(data.reduce((max, row) => Math.max(max, row.value, row.secondary ?? 0), 1));
  let width = $state(0);
  let stride = $derived(Math.max(1, Math.ceil((data.length * 45) / Math.max(1, width))));
</script>

<div class="flex h-40 gap-2 text-[10px] text-bambu-gray" role="figure" aria-label={label}>
  <div class="flex flex-col justify-between pb-5 text-right tabular-nums">
    <span>{maximum}{unit}</span>
    <span>{+(maximum / 2).toFixed(1)}{unit}</span>
    <span>0</span>
  </div>
  <div class="flex flex-1 min-w-0 relative" bind:clientWidth={width}>
    <div class="absolute inset-0 bottom-5 border-y border-dashed border-bambu-gray/30">
      <div class="h-1/2 border-b border-dashed border-bambu-gray/30"></div>
    </div>
    {#each data as row, index}
      {@const detail = [
        row.name,
        label + ' ' + row.value + unit,
        secondaryLabel && secondaryLabel + ' ' + row.secondary,
      ]
        .filter(Boolean)
        .join(' · ')}
      <div
        class="relative flex-1 min-w-0 flex justify-center items-end gap-px mb-5 px-px hover:bg-bambu-gray/10"
        title={detail}
      >
        <span class="sr-only">{detail}</span>
        <div
          class="w-4/5 rounded-t-sm"
          style:height={(row.value / maximum) * 100 + '%'}
          style:background-color={color}
        ></div>
        {#if row.secondary !== undefined}
          <div class="w-4/5 rounded-t-sm bg-red-500" style:height={(row.secondary / maximum) * 100 + '%'}></div>
        {/if}
        {#if index % stride === 0}
          <span class="absolute top-full mt-1 whitespace-nowrap">{row.name}</span>
        {/if}
      </div>
    {/each}
  </div>
</div>
