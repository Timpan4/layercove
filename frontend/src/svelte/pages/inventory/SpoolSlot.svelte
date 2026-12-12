<script lang="ts">
  import { computeEffectiveFill, getFillBarColor } from '../../../utils/amsHelpers';
  import { styles } from './styles';
  import { trayColorToCSS, isTrayEmpty, getEmptySlotKind, type SpoolSlotProps } from './AmsUnitCardTypes';

  let { tray, slotIndex, isActive, fillOverride, spoolmanFill, onClick }: SpoolSlotProps = $props();
  const isEmpty = $derived(isTrayEmpty(tray));
  const emptyKind = $derived(getEmptySlotKind(tray));
  const color = $derived(trayColorToCSS(tray.tray_color));
  const effectiveFill = $derived(computeEffectiveFill(spoolmanFill, tray.remain, fillOverride));
</script>

<button
  type="button"
  disabled={!onClick}
  class={`relative flex flex-col items-center p-2.5 rounded-lg transition-all ${isActive ? 'ring-2 ring-bambu-green' : ''} ${onClick ? 'cursor-pointer hover:bg-white/5' : ''}`}
  onclick={onClick}
  title={onClick ? `AMS Slot ${slotIndex + 1}` : undefined}
>
  <div class="relative w-16 h-16 mb-1">
    {#if isEmpty}<div
        class="w-full h-full rounded-full border-2 border-dashed border-gray-500 flex items-center justify-center"
      >
        <div class="w-3 h-3 rounded-full bg-gray-600"></div>
      </div>{:else}<svg viewBox="0 0 56 56" class="w-full h-full">
        <circle cx="28" cy="28" r="26" fill={color} />
        <circle cx="28" cy="28" r="20" fill={color} use:styles={{ filter: 'brightness(0.85)' }} />
        <ellipse cx="20" cy="20" rx="6" ry="4" fill="white" opacity="0.3" />
        <circle cx="28" cy="28" r="8" fill="#2d2d2d" />
        <circle cx="28" cy="28" r="5" fill="#1a1a1a" />
      </svg>{/if}
    {#if isActive}<div
        class="absolute -bottom-1 left-1/2 -translate-x-1/2 w-2.5 h-2.5 bg-bambu-green rounded-full"
      ></div>{/if}
  </div>

  <span
    class="text-sm text-white/70 truncate max-w-full"
    title={emptyKind === 'reset' ? 'Spool loaded — slot not configured' : undefined}
  >
    {isEmpty ? (emptyKind === 'reset' ? '?' : 'Empty') : tray.tray_type || 'Unknown'}
  </span>

  {#if !isEmpty && effectiveFill !== null && effectiveFill >= 0}<div
      class="w-full h-1 bg-bambu-dark-tertiary rounded-full overflow-hidden mt-1"
    >
      <div
        class="h-full rounded-full transition-all"
        use:styles={{
          width: `${effectiveFill}%`,
          backgroundColor: getFillBarColor(effectiveFill),
        }}
      ></div>
    </div>{/if}

  <span class="absolute top-1 right-1 text-xs text-white/30">{slotIndex + 1}</span>
</button>
