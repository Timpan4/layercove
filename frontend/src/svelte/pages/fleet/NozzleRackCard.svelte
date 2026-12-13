<script lang="ts">
  import { parseFilamentColor, isLightColor } from '../../../utils/colors';
  import NozzleSlotHoverCard from './NozzleSlotHoverCard.svelte';
  import { t } from '../../i18n';
  import { inlineStyles } from './dom';

  let {
    slots,
    filamentInfo,
  }: {
    slots: import('../../../api/client').NozzleRackSlot[];
    filamentInfo?: Record<
      string,
      {
        name: string;
        k: number | null;
      }
    >;
  } = $props();
  const rackNozzles = $derived(slots.filter((s) => s.id >= 2));
  const RACK_SIZE = 6;
  const RACK_BASE_ID = 16;
  const rackSlots: import('../../../api/client').NozzleRackSlot[] = $derived(
    Array.from(
      {
        length: RACK_SIZE,
      },
      (_, i) =>
        rackNozzles.find((s) => s.id === RACK_BASE_ID + i) ?? {
          id: -(i + 1),
          nozzle_type: '',
          nozzle_diameter: '',
          wear: null,
          stat: null,
          max_temp: 0,
          serial_number: '',
          filament_color: '',
          filament_id: '',
          filament_type: '',
        },
    ),
  );
</script>

<div class="text-center px-2.5 py-1.5 bg-bambu-dark rounded-lg flex-[2_1_190px] flex flex-col justify-center">
  <p class="text-[9px] text-bambu-gray mb-1">{$t('printers.nozzleRack')}</p>
  <div class="flex gap-[3px] justify-center">
    {#each rackSlots as slot, i (slot.id >= 0 ? slot.id : `empty-${i}`)}
      {@const isEmpty = !slot.nozzle_diameter && !slot.nozzle_type}
      {@const filamentBg = !isEmpty ? parseFilamentColor(slot.filament_color) : null}
      {@const lightBg = filamentBg ? isLightColor(slot.filament_color) : false}
      <NozzleSlotHoverCard
        {slot}
        index={i}
        filamentName={slot.filament_id ? filamentInfo?.[slot.filament_id]?.name : undefined}
      >
        <div
          class={`w-7 h-7 rounded flex items-center justify-center cursor-default transition-colors border-b-2 ${isEmpty ? 'bg-bambu-dark-tertiary/20 border-bambu-dark-tertiary/20' : 'bg-bambu-dark-tertiary/40 border-bambu-dark-tertiary/40'}`}
          style={inlineStyles(
            filamentBg
              ? {
                  backgroundColor: filamentBg,
                }
              : undefined,
          )}
        >
          <span
            class={`text-[10px] font-semibold ${isEmpty ? 'text-bambu-gray/30' : lightBg ? 'text-black/80' : 'text-white'}`}
            style={inlineStyles(
              filamentBg && !lightBg
                ? {
                    textShadow: '0 1px 3px rgba(0,0,0,0.9)',
                  }
                : undefined,
            )}
          >
            {isEmpty ? '—' : slot.nozzle_diameter || '?'}
          </span>
        </div>
      </NozzleSlotHoverCard>
    {/each}
  </div>
</div>
