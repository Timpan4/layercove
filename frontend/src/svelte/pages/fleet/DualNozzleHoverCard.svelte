<script lang="ts">
  import { parseFilamentColor } from '../../../utils/colors';
  import { nozzleTypeName, nozzleFlowName } from './PrintersPageData';
  import { t } from '../../i18n';
  import { untrack, onMount, type Snippet } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    leftSlot,
    rightSlot,
    activeNozzle,
    filamentInfo,
    children,
  }: {
    leftSlot?: import('../../../api/client').NozzleRackSlot;
    rightSlot?: import('../../../api/client').NozzleRackSlot;
    activeNozzle: 'L' | 'R';
    filamentInfo?: Record<
      string,
      {
        name: string;
        k: number | null;
      }
    >;
    children: Snippet;
  } = $props();
  let isVisible = $state.raw(false);
  let position = $state.raw<'top' | 'bottom'>('top');
  const triggerRef: { current: HTMLDivElement | null } = { current: null };
  const cardRef: { current: HTMLDivElement | null } = { current: null };
  const timeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  $effect(() => {
    void [isVisible];
    return untrack(() => {
      if (isVisible && triggerRef.current && cardRef.current) {
        const triggerRect = triggerRef.current.getBoundingClientRect();
        const cardHeight = cardRef.current.offsetHeight;
        const headerHeight = 56;
        const spaceAbove = triggerRect.top - headerHeight;
        const spaceBelow = window.innerHeight - triggerRect.bottom;
        if (spaceAbove < cardHeight + 12 && spaceBelow > spaceAbove) {
          position = 'bottom';
        } else {
          position = 'top';
        }
      }
    });
  });
  const handleMouseEnter = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    timeoutRef.current = setTimeout(() => (isVisible = true), 80);
  };
  const handleMouseLeave = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    timeoutRef.current = setTimeout(() => (isVisible = false), 100);
  };
  onMount(() => {
    return () => {
      if (timeoutRef.current) clearTimeout(timeoutRef.current);
    };
  });
</script>

{#snippet renderColumn(slot: import('../../../api/client').NozzleRackSlot, side: 'L' | 'R')}
  {@const isActive = activeNozzle === side}
  {@const typeFull = nozzleTypeName(slot.nozzle_type, $t)}
  {@const flowFull = nozzleFlowName(slot.nozzle_type, $t)}
  {@const filamentCss = parseFilamentColor(slot.filament_color)}
  {@const filamentName = slot.filament_id ? filamentInfo?.[slot.filament_id]?.name : undefined}
  <div class="flex-1 space-y-1.5">
    <div
      class={`text-[10px] font-bold pb-1 border-b border-bambu-dark-tertiary/50 ${isActive ? 'text-amber-700 dark:text-amber-400' : 'text-bambu-gray'}`}
    >
      {side === 'L' ? $t('common.left') : $t('common.right')}
    </div>
    {#if slot.nozzle_diameter}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleDiameter')}</span>
        <span class="text-xs text-white font-semibold">{slot.nozzle_diameter} mm</span>
      </div>{/if}
    {#if typeFull}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleType')}</span>
        <span class="text-[10px] text-white font-semibold">{typeFull}</span>
      </div>{/if}
    {#if flowFull}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleFlow')}</span>
        <span class="text-[10px] text-white font-semibold">{flowFull}</span>
      </div>{/if}
    <div class="flex items-center justify-between">
      <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleStatus')}</span>
      <span
        class={`text-[10px] font-bold px-1.5 py-0.5 rounded ${isActive ? 'bg-green-900/50 text-green-400' : 'bg-bambu-dark-tertiary text-bambu-gray'}`}
      >
        {isActive ? $t('printers.nozzleActive') : $t('printers.nozzleIdle')}
      </span>
    </div>
    {#if slot.wear != null}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleWear')}</span>
        <span class="text-xs text-white font-semibold">{slot.wear}%</span>
      </div>{/if}

    {#if side === 'R' && slot.max_temp > 0}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleMaxTemp')}</span>
        <span class="text-xs text-white font-semibold">{slot.max_temp}°C</span>
      </div>{/if}
    {#if side === 'R' && slot.serial_number}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleSerial')}</span>
        <span class="text-[10px] text-white font-mono">{slot.serial_number}</span>
      </div>{/if}
    {#if filamentCss || slot.filament_type || slot.filament_id}<div class="flex items-center justify-between">
        <span class="text-[10px] text-bambu-gray">{$t('printers.nozzleFilament')}</span>
        <div class="flex items-center gap-1">
          {#if filamentCss}<div
              class="w-3 h-3 rounded-sm border border-white/20"
              style={inlineStyles({
                backgroundColor: filamentCss,
              })}
            ></div>{/if}
          <span class="text-[10px] text-white font-semibold truncate max-w-[100px]">
            {filamentName || slot.filament_type || slot.filament_id || ''}
          </span>
        </div>
      </div>{/if}
  </div>
{/snippet}
{#if !leftSlot && !rightSlot}{@render children?.()}{:else}<div
    role="group"
    onfocusin={handleMouseEnter}
    onfocusout={handleMouseLeave}
    bind:this={triggerRef.current}
    class="relative flex-1"
    onmouseenter={handleMouseEnter}
    onmouseleave={handleMouseLeave}
  >
    {@render children?.()}

    {#if isVisible}<div
        bind:this={cardRef.current}
        class={`
            absolute left-1/2 -translate-x-1/2 z-50
            ${position === 'top' ? 'bottom-full mb-2' : 'top-full mt-2'}
            animate-in fade-in-0 zoom-in-95 duration-150
          `}
        style={inlineStyles({
          maxWidth: 'calc(100vw - 24px)',
        })}
      >
        <div
          class="w-96 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl overflow-hidden backdrop-blur-sm"
        >
          <div class="p-2.5 flex gap-3">
            {#if leftSlot}{@render renderColumn(leftSlot, 'L')}{/if}
            {#if leftSlot && rightSlot}<div class="w-px bg-bambu-dark-tertiary/50"></div>{/if}
            {#if rightSlot}{@render renderColumn(rightSlot, 'R')}{/if}
          </div>
        </div>

        <div
          class={`
              absolute left-1/2 -translate-x-1/2 w-0 h-0
              border-l-[6px] border-l-transparent
              border-r-[6px] border-r-transparent
              ${position === 'top' ? 'top-full border-t-[6px] border-t-bambu-dark-tertiary' : 'bottom-full border-b-[6px] border-b-bambu-dark-tertiary'}
            `}
        ></div>
      </div>{/if}
  </div>{/if}
