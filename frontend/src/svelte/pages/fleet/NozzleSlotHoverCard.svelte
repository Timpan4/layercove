<script lang="ts">
  import { parseFilamentColor } from '../../../utils/colors';
  import { nozzleTypeName, nozzleFlowName } from './PrintersPageData';
  import { t } from '../../i18n';
  import { untrack, onMount, type Snippet } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    slot,
    index,
    activeStatus,
    filamentName,
    children,
  }: {
    slot: import('../../../api/client').NozzleRackSlot;
    index: number;
    activeStatus?: boolean;
    filamentName?: string;
    children: Snippet;
  } = $props();
  let isVisible = $state.raw(false);
  let position = $state.raw<'top' | 'bottom'>('top');
  const triggerRef: { current: HTMLDivElement | null } = { current: null };
  const cardRef: { current: HTMLDivElement | null } = { current: null };
  const timeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  const isEmpty = $derived(!slot.nozzle_diameter && !slot.nozzle_type);
  const isMounted = $derived(slot.stat === 1);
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
  const filamentCss = $derived(parseFilamentColor(slot.filament_color));
  const typeFull = $derived(nozzleTypeName(slot.nozzle_type, $t));
  const flowFull = $derived(nozzleFlowName(slot.nozzle_type, $t));
</script>

<div
  role="group"
  onfocusin={handleMouseEnter}
  onfocusout={handleMouseLeave}
  bind:this={triggerRef.current}
  class="relative"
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
        class="w-44 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl overflow-hidden backdrop-blur-sm"
      >
        {#if isEmpty}<div class="px-3 py-2 text-xs text-bambu-gray text-center whitespace-nowrap">
            Slot {index + 1} — Empty
          </div>{:else}<div class="p-2.5 space-y-1.5">
            <div class="flex items-center justify-between">
              <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                {$t('printers.nozzleDiameter')}
              </span>
              <span class="text-xs text-white font-semibold">{slot.nozzle_diameter} mm</span>
            </div>

            {#if typeFull}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleType')}
                </span>
                <span class="text-xs text-white font-semibold truncate max-w-[100px]">{typeFull}</span>
              </div>{/if}

            {#if flowFull}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleFlow')}
                </span>
                <span class="text-xs text-white font-semibold">{flowFull}</span>
              </div>{/if}

            <div class="flex items-center justify-between">
              <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                {$t('printers.nozzleStatus')}
              </span>
              <span
                class={`text-[10px] font-bold px-1.5 py-0.5 rounded ${activeStatus || isMounted ? 'bg-green-900/50 text-green-400' : 'bg-bambu-dark-tertiary text-bambu-gray'}`}
              >
                {activeStatus
                  ? $t('printers.nozzleActive')
                  : isMounted
                    ? $t('printers.nozzleMounted')
                    : $t('printers.nozzleDocked')}
              </span>
            </div>

            {#if slot.wear != null}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleWear')}
                </span>
                <span class="text-xs text-white font-semibold">{slot.wear}%</span>
              </div>{/if}

            {#if slot.max_temp > 0}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleMaxTemp')}
                </span>
                <span class="text-xs text-white font-semibold">{slot.max_temp}°C</span>
              </div>{/if}

            {#if slot.serial_number}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleSerial')}
                </span>
                <span class="text-[10px] text-white font-mono truncate max-w-[80px]">
                  {slot.serial_number}
                </span>
              </div>{/if}

            {#if filamentCss || slot.filament_type}<div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.nozzleFilament')}
                </span>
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
          </div>{/if}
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
</div>
