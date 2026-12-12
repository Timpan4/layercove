<script lang="ts">
  import WaterDropEmpty from './WaterDropEmpty.svelte';
  import WaterDropHalf from './WaterDropHalf.svelte';
  import WaterDropFull from './WaterDropFull.svelte';
  import { styles } from './styles';

  let {
    humidity,
    goodThreshold = 40,
    fairThreshold = 60,
  }: { humidity: number; goodThreshold?: number; fairThreshold?: number } = $props();
  const { textColor, DropComponent } = $derived.by(() => {
    let textColor: string;
    let DropComponent;
    if (humidity <= goodThreshold) {
      textColor = '#22a352';
      DropComponent = WaterDropEmpty;
    } else if (humidity <= fairThreshold) {
      textColor = '#d4a017';
      DropComponent = WaterDropHalf;
    } else {
      textColor = '#c62828';
      DropComponent = WaterDropFull;
    }
    return { textColor, DropComponent };
  });
</script>

<div class="flex items-center gap-0.5">
  <DropComponent className="w-3 h-3.5" />
  <span class="font-medium tabular-nums text-xs" use:styles={{ color: textColor }}>{humidity}%</span>
</div>
