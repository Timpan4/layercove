<script lang="ts">
  import { type TemperatureIndicatorProps } from './PrintersPageData';
  import ThermometerEmpty from './ThermometerEmpty.svelte';
  import ThermometerHalf from './ThermometerHalf.svelte';
  import ThermometerFull from './ThermometerFull.svelte';
  import { inlineStyles } from './dom';
  import { type Component } from 'svelte';

  let {
    temp,
    goodThreshold = 28,
    fairThreshold = 35,
    onClick,
    compact,
  }: TemperatureIndicatorProps = $props();
  const good = $derived(typeof goodThreshold === 'number' ? goodThreshold : 28);
  const fair = $derived(typeof fairThreshold === 'number' ? fairThreshold : 35);
  const { textColor, statusText, ThermoComponent } = $derived.by(() => {
    let textColor: string;
    let statusText: string;
    let ThermoComponent: Component<{
      className?: string;
    }>;
    if (temp <= good) {
      textColor = '#22a352';
      statusText = 'Good';
      ThermoComponent = ThermometerEmpty;
    } else if (temp <= fair) {
      textColor = '#d4a017';
      statusText = 'Fair';
      ThermoComponent = ThermometerHalf;
    } else {
      textColor = '#c62828';
      statusText = 'Bad';
      ThermoComponent = ThermometerFull;
    }
    return { textColor, statusText, ThermoComponent };
  });
</script>

<button
  type="button"
  onclick={onClick}
  class={`flex items-center gap-1 ${onClick ? 'cursor-pointer hover:opacity-80 transition-opacity' : ''}`}
  title={`Temperature: ${temp}°C - ${statusText}${onClick ? ' (click for history)' : ''}`}
>
  <ThermoComponent className={compact ? 'w-2.5 h-3' : 'w-3 h-4'} />
  <span
    class={`tabular-nums text-right ${compact ? 'text-[10px] w-8' : 'w-12'}`}
    style={inlineStyles({
      color: textColor,
    })}
  >
    {temp}°C
  </span>
</button>
