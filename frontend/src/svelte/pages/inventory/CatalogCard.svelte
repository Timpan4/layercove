<script lang="ts">
  import { type InventorySpool } from '../../../api/client';
  import { resolveSpoolColorName } from './catalog';
  import { getSwatchStyle } from '../../../utils/colors';
  import SpoolCircle from './SpoolCircle.svelte';
  import { styles } from './styles';
  import {
    type SlotInfo,
    spoolColor,
    spoolRemaining,
    spoolPct,
    spoolDisplayName,
    assignmentLabel,
  } from './SpoolBuddyInventoryPageTypes';

  let {
    spool,
    assignment,
    onClick,
  }: {
    spool: InventorySpool;
    assignment?: SlotInfo;
    onClick: () => void;
  } = $props();
  const color = $derived(spoolColor(spool));
  const pct = $derived(spoolPct(spool));
  const remaining = $derived(spoolRemaining(spool));
  const colorName = $derived(resolveSpoolColorName(spool.color_name, spool.rgba));
</script>

<button
  onclick={onClick}
  class="bg-bambu-dark-secondary rounded-xl p-3 flex flex-col items-center text-center gap-1.5 border border-transparent hover:border-bambu-green/50 transition-colors"
>
  <SpoolCircle {color} size={56} />

  <p class="text-xs font-semibold text-white leading-tight truncate w-full">
    {spoolDisplayName(spool)}
  </p>

  <div class="flex items-center gap-1 min-w-0 max-w-full">
    <span
      class="w-2.5 h-2.5 rounded-full shrink-0 border border-white/10"
      use:styles={getSwatchStyle(spool.rgba)}
    ></span>
    <span class="text-[11px] text-white/50 truncate">
      {colorName || '-'}
    </span>
  </div>

  <div class="w-full space-y-0.5">
    <div class="h-1.5 bg-bambu-dark-tertiary rounded-full overflow-hidden">
      <div
        class={`h-full rounded-full ${pct > 50 ? 'bg-bambu-green' : pct > 20 ? 'bg-yellow-500' : 'bg-red-500'}`}
        use:styles={{ width: `${Math.min(pct, 100)}%` }}
      ></div>
    </div>
    <p class="text-[11px] text-white/40">
      {Math.round(remaining)}g ({Math.round(pct)}%)
    </p>
  </div>

  {#if assignment}<span class="px-2 py-0.5 rounded text-[10px] font-bold bg-bambu-green/20 text-bambu-green">
      {assignmentLabel(assignment)}
    </span>{/if}
</button>
