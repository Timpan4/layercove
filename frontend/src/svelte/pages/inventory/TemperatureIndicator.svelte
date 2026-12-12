<script lang="ts">
  import ThermometerEmpty from './ThermometerEmpty.svelte';
  import ThermometerHalf from './ThermometerHalf.svelte';
  import ThermometerFull from './ThermometerFull.svelte';
  import { styles } from './styles';

  let {
    temp,
    goodThreshold = 28,
    fairThreshold = 35,
  }: { temp: number; goodThreshold?: number; fairThreshold?: number } = $props();
  const { textColor, ThermoComponent } = $derived.by(() => {
    let textColor: string;
    let ThermoComponent;
    if (temp <= goodThreshold) {
      textColor = '#22a352';
      ThermoComponent = ThermometerEmpty;
    } else if (temp <= fairThreshold) {
      textColor = '#d4a017';
      ThermoComponent = ThermometerHalf;
    } else {
      textColor = '#c62828';
      ThermoComponent = ThermometerFull;
    }
    return { textColor, ThermoComponent };
  });
</script>

<div class="flex items-center gap-0.5">
  <ThermoComponent className="w-3 h-3.5" />
  <span class="font-medium tabular-nums text-xs" use:styles={{ color: textColor }}>{temp}°C</span>
</div>
