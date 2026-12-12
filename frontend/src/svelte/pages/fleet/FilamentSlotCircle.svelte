<script lang="ts">
  import { inlineStyles } from './dom';

  interface FilamentSlotCircleProps {
    trayColor?: string | null;
    trayType?: string | null;
    isEmpty: boolean;
    emptyKind?: 'physical' | 'reset' | null;
    slotNumber: number | string;
  }
  function isLightFilamentColor(hex: string): boolean {
    if (!hex || hex.length < 6) return false;
    const r = parseInt(hex.slice(0, 2), 16);
    const g = parseInt(hex.slice(2, 4), 16);
    const b = parseInt(hex.slice(4, 6), 16);
    return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.6;
  }
  let { trayColor, trayType, isEmpty, emptyKind, slotNumber }: FilamentSlotCircleProps = $props();
  const emptyBorderColor = $derived(emptyKind === 'reset' ? '#3d3d3d' : '#666');
</script>

<div
  class="w-3.5 h-3.5 rounded-full mx-auto mb-0.5 border-2 flex items-center justify-center"
  style={inlineStyles({
    backgroundColor: trayColor ? `#${trayColor}` : trayType ? '#333' : 'transparent',
    borderColor: isEmpty ? emptyBorderColor : 'rgba(255,255,255,0.1)',
    borderStyle: isEmpty ? 'dashed' : 'solid',
  })}
>
  <span
    class="text-[6px] font-bold leading-none select-none"
    style={inlineStyles({
      color: trayColor && isLightFilamentColor(trayColor) ? '#000' : '#fff',
    })}
  >
    {slotNumber}
  </span>
</div>
