<script lang="ts">
  import { type HumidityIndicatorProps } from './PrintersPageData';
  import WaterDropEmpty from './WaterDropEmpty.svelte';
  import WaterDropHalf from './WaterDropHalf.svelte';
  import WaterDropFull from './WaterDropFull.svelte';
  import { inlineStyles } from './dom';
  import { type Component } from 'svelte';

  let {
    humidity,
    goodThreshold = 40,
    fairThreshold = 60,
    onClick,
    compact,
  }: HumidityIndicatorProps = $props();
  const humidityValue = $derived(typeof humidity === 'string' ? parseInt(humidity, 10) : humidity);
  const good = $derived(typeof goodThreshold === 'number' ? goodThreshold : 40);
  const fair = $derived(typeof fairThreshold === 'number' ? fairThreshold : 60);
  const { textColor, statusText, DropComponent } = $derived.by(() => {
    let textColor: string;
    let statusText: string;
    if (isNaN(humidityValue)) {
      textColor = '#C3C2C1';
      statusText = 'Unknown';
    } else if (humidityValue <= good) {
      textColor = '#22a352';
      statusText = 'Good';
    } else if (humidityValue <= fair) {
      textColor = '#d4a017';
      statusText = 'Fair';
    } else {
      textColor = '#c62828';
      statusText = 'Bad';
    }
    let DropComponent: Component<{
      className?: string;
    }>;
    if (isNaN(humidityValue)) {
      DropComponent = WaterDropEmpty;
    } else if (humidityValue <= good) {
      DropComponent = WaterDropEmpty;
    } else if (humidityValue <= fair) {
      DropComponent = WaterDropHalf;
    } else {
      DropComponent = WaterDropFull;
    }
    return { textColor, statusText, DropComponent };
  });
</script>

<button
  type="button"
  onclick={onClick}
  class={`flex items-center gap-1 ${onClick ? 'cursor-pointer hover:opacity-80 transition-opacity' : ''}`}
  title={`Humidity: ${humidityValue}% - ${statusText}${onClick ? ' (click for history)' : ''}`}
>
  <DropComponent className={compact ? 'w-2.5 h-3' : 'w-3 h-4'} />
  <span
    class={`font-medium tabular-nums ${compact ? 'text-[10px]' : 'text-xs'}`}
    style={inlineStyles({
      color: textColor,
    })}
  >
    {humidityValue}%
  </span>
</button>
