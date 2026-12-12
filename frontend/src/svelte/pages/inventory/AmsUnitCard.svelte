<script lang="ts">
  import HumidityIndicator from './HumidityIndicator.svelte';
  import TemperatureIndicator from './TemperatureIndicator.svelte';
  import NozzleBadge from './NozzleBadge.svelte';
  import SpoolSlot from './SpoolSlot.svelte';
  import { isTrayEmpty, getAmsName, type AmsUnitCardProps } from './AmsUnitCardTypes';

  let {
    unit,
    activeSlot,
    onConfigureSlot,
    isDualNozzle,
    nozzleSide,
    thresholds,
    fillOverrides,
    spoolmanFillOverrides,
  }: AmsUnitCardProps = $props();
  const trays = $derived(unit.tray || []);
  const isHt = $derived(unit.is_ams_ht);
  const slotCount = $derived(isHt ? 1 : 4);
</script>

<div class="bg-bambu-dark-secondary rounded-lg p-3">
  <div class="flex items-center justify-between mb-2">
    <div class="flex items-center gap-1.5">
      <span class="text-white font-medium text-base">{getAmsName(unit.id)}</span>
      {#if isDualNozzle && nozzleSide}<NozzleBadge side={nozzleSide} />{/if}
    </div>
    <div class="flex items-center gap-2">
      {#if unit.temp != null}<TemperatureIndicator
          temp={unit.temp}
          goodThreshold={thresholds?.tempGood}
          fairThreshold={thresholds?.tempFair}
        />{/if}
      {#if unit.humidity != null}<HumidityIndicator
          humidity={unit.humidity}
          goodThreshold={thresholds?.humidityGood}
          fairThreshold={thresholds?.humidityFair}
        />{/if}
    </div>
  </div>

  <div class={`grid ${isHt ? 'grid-cols-1 max-w-[100px] mx-auto' : 'grid-cols-4'} gap-2`}>
    {#each Array.from({ length: slotCount }) as _, i}
      {@const tray = trays.find((slot) => slot.id === i) ?? {
        id: i,
        tray_color: null,
        tray_type: '',
        tray_sub_brands: null,
        tray_id_name: null,
        tray_info_idx: null,
        remain: -1,
        k: null,
        cali_idx: null,
        tag_uid: null,
        tray_uuid: null,
        nozzle_temp_min: null,
        nozzle_temp_max: null,
        drying_temp: null,
        drying_time: null,
        state: null,
      }}
      <SpoolSlot
        {tray}
        slotIndex={i}
        isActive={activeSlot === i}
        fillOverride={fillOverrides?.[`${unit.id}-${i}`] ?? null}
        spoolmanFill={spoolmanFillOverrides?.[`${unit.id}-${i}`] ?? null}
        onClick={onConfigureSlot
          ? () => onConfigureSlot(unit.id, i, isTrayEmpty(tray) ? null : tray)
          : undefined}
      />
    {/each}
  </div>
</div>
