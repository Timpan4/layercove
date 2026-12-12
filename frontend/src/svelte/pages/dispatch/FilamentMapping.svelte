<script lang="ts">
  import { untrack } from 'svelte';
  import { Circle, Check, AlertTriangle, RefreshCw, ChevronDown, ChevronUp, Palette } from '@lucide/svelte';
  import { t } from '../../i18n';
  import type { SpoolAssignment } from '../../../api/client';
  import { getColorName } from '../../../utils/colors';
  import type { PrinterData } from './printers.svelte';
  import type { ManualMappings, PrinterMapping } from './mapping';
  import type { filamentLabels } from './filamentLabels.svelte';

  let { printerId, mapping, fleet, labels, manual = $bindable(), force = $bindable(),
    externalSpool = false, materialUnknown = false, defaultExpanded = false, spools,
    currencySymbol = '', defaultCostPerKg = 0, inline = false }: {
    printerId: number;
    mapping: PrinterMapping;
    fleet: PrinterData;
    labels?: ReturnType<typeof filamentLabels>;
    manual: Record<number, ManualMappings>;
    force?: Record<number, boolean>;
    externalSpool?: boolean;
    materialUnknown?: boolean;
    defaultExpanded?: boolean;
    spools?: Map<number, SpoolAssignment>;
    currencySymbol?: string;
    defaultCostPerKg?: number;
    inline?: boolean;
  } = $props();

  let expanded = $state(untrack(() => defaultExpanded));
  const refreshing = $derived(fleet.refreshing.has(printerId));
  const missing = $derived(mapping.rows.some(row => row.status === 'mismatch'));
  const different = $derived(mapping.rows.some(row => row.status === 'type_only'));
  const statusColor = $derived(materialUnknown ? '#facc15' : missing ? '#f97316' : different ? '#facc15' : '#00ae42');
  const totalCost = $derived(mapping.rows.reduce((sum, row) => {
    if (!row.loaded) return sum;
    const cost = spools?.get(row.loaded.globalTrayId)?.spool?.cost_per_kg ?? defaultCostPerKg;
    return sum + row.used_grams / 1000 * Math.max(0, cost);
  }, 0));
  const hasCost = $derived([...spools?.values() ?? []].some(item => (item.spool?.cost_per_kg ?? 0) > 0));

  function change(slot: number, value: string) {
    if (slot <= 0) return;
    const next = { ...manual[printerId] };
    if (value === '') delete next[slot];
    else next[slot] = Number(value);
    manual[printerId] = next;
  }

  function detail(tray: number) {
    const spool = spools?.get(tray)?.spool;
    const grams = spool ? Math.max(0, Math.round(spool.label_weight - spool.weight_used)) : null;
    const remaining = grams == null ? '' : $t('printModal.slotRemainingShort', { grams, defaultValue: ` - ${grams}g left` });
    const fts = mapping.status?.fila_switch;
    const extruder = fts?.installed ? fts.out_extruders[fts.in_slots.indexOf(tray)] : null;
    return remaining + (extruder == null ? '' : ` [${$t(extruder === 1 ? 'printModal.leftNozzle' : 'printModal.rightNozzle')}]`);
  }
</script>

<div class:mb-4={!inline}>
  {#if !inline}
    <button type="button" aria-expanded={expanded} onclick={() => expanded = !expanded}
      class="flex items-center gap-2 text-sm text-bambu-gray hover:text-white transition-colors w-full">
      <Circle class="w-4 h-4" fill={statusColor} stroke="none" />
      <span>{externalSpool ? 'External spool' : $t('printModal.filamentMapping')}</span>
      {#if materialUnknown}
        <span class="text-xs text-yellow-700 dark:text-yellow-400">(Not reported)</span>
      {:else if missing}
        <span class="text-xs text-orange-700 dark:text-orange-400">(Type not found)</span>
      {:else if different}
        <span class="text-xs text-yellow-700 dark:text-yellow-400">(Color mismatch)</span>
      {:else}
        <span class="text-xs text-bambu-green">(Ready)</span>
      {/if}
      {#if expanded}<ChevronUp class="w-4 h-4 ml-auto" />{:else}<ChevronDown class="w-4 h-4 ml-auto" />{/if}
    </button>
  {/if}
  {#if inline || expanded}
    <div class="mt-2 bg-bambu-dark rounded-lg p-3 space-y-2">
      <div class="flex items-center justify-between mb-2">
        <span class="text-xs text-bambu-gray">
          {inline ? 'Custom slot mapping' : externalSpool && !mapping.loaded.length ? '' : 'Click to change slot assignment'}
        </span>
        <button type="button" onclick={() => fleet.refresh(printerId)}
          class="flex items-center gap-1 px-2 py-0.5 text-xs rounded border border-bambu-gray/30 hover:border-bambu-gray hover:bg-bambu-dark-tertiary transition-colors text-bambu-gray hover:text-white"
          disabled={refreshing}>
          <RefreshCw class="w-3 h-3 {refreshing ? 'animate-spin' : ''}" />
          <span>Re-read</span>
        </button>
      </div>
      {#each mapping.rows as item, index}
        {@const slotId = item.slot_id}
        {@const { resolvedName, colorLabel } = labels?.(index) ?? { resolvedName: item.type, colorLabel: getColorName(item.color) }}
        <div class="space-y-1">
          <div
            class="grid items-center gap-2 text-xs"
            style="grid-template-columns:16px minmax(70px,1fr) auto minmax(0,2fr) 16px"
          >
            <span title={`Required: ${resolvedName} - ${colorLabel}`}>
              <Circle class="w-3 h-3" fill={item.color} stroke={item.color} />
            </span>
            <span class="text-white truncate flex items-center gap-1">
              {#if item.nozzle_id != null}
                <span
                  class="inline-flex items-center justify-center w-3.5 h-3.5 rounded text-[9px] font-bold leading-none bg-bambu-gray/20 text-bambu-gray shrink-0"
                  title={item.nozzle_id === 1 ? $t('printModal.leftNozzleTooltip') : $t('printModal.rightNozzleTooltip')}
                >
                  {item.nozzle_id === 1 ? $t('printModal.leftNozzle') : $t('printModal.rightNozzle')}
                </span>
              {/if}
              {resolvedName} <span class="text-bambu-gray">({item.used_grams}g)</span>
            </span>
            <span class="text-bambu-gray">→</span>
            {#if externalSpool && mapping.loaded.length === 0}
              <span class="text-xs text-bambu-gray">Not reported</span>
            {:else}
              <select aria-label={`${resolvedName} · ${slotId}`}
              value={item.loaded?.globalTrayId ?? ''}
              onchange={(e) => change(slotId, e.currentTarget.value)}
              class={`flex-1 px-2 py-1 rounded border text-xs bg-bambu-dark-secondary focus:outline-none focus:ring-1 focus:ring-bambu-green ${
                item.status === 'match'
                  ? 'border-bambu-green/50 text-bambu-green'
                  : item.status === 'type_only'
                  ? 'border-yellow-500 dark:border-yellow-400/50 text-yellow-700 dark:text-yellow-400'
                  : 'border-orange-500 dark:border-orange-400/50 text-orange-700 dark:text-orange-400'
              } ${item.isManual ? 'ring-1 ring-blue-400/50' : ''}`}
              title={item.isManual ? 'Manually selected' : 'Auto-matched'}
            >
              <option value="" class="bg-bambu-dark text-bambu-gray">
                -- Select slot --
              </option>
              {#each mapping.loaded as f (f.globalTrayId)}
                    {#if !inline || item.nozzle_id == null || mapping.status?.fila_switch?.installed || item.nozzle_id === f.extruderId}
                      <option value={f.globalTrayId} class="bg-bambu-dark text-white">
                        {f.label}: {f.traySubBrands || f.type} ({f.colorName}){detail(f.globalTrayId)}
                      </option>
                    {/if}
                  {/each}
            </select>
            {/if}
            {#if materialUnknown}
              <span title="Loaded material is not reported">
                <AlertTriangle class="w-3 h-3 text-yellow-600 dark:text-yellow-400" />
              </span>
            {:else if item.status === 'match'}
              <Check class="w-3 h-3 text-bambu-green" />
            {:else if item.status === 'type_only'}
              <span title="Same type, different color">
                <AlertTriangle class="w-3 h-3 text-yellow-600 dark:text-yellow-400" />
              </span>
            {:else}
              <span title="Filament type not loaded">
                <AlertTriangle class="w-3 h-3 text-orange-600 dark:text-orange-400" />
              </span>
            {/if}
          </div>
          {#if force && slotId > 0}
            <label class="inline-flex items-center gap-1.5 text-xs text-bambu-gray cursor-pointer select-none pl-5">
              <input
                type="checkbox"
                bind:checked={force[slotId]}
                class="accent-bambu-green w-3 h-3"
              />
              <Palette class="w-3 h-3" />
              {$t('printModal.forceColorMatch')}
            </label>
          {/if}
        </div>
      {/each}
      {#if !inline}
        <div class="text-xs text-bambu-gray">
          {$t('printModal.totalCost')}
          <span class="text-white">{totalCost > 0 || hasCost ? `${currencySymbol}${totalCost.toFixed(2)}` : 'N/A'}</span>
        </div>
        {#if missing && !materialUnknown}
          <p class="text-xs text-orange-700 dark:text-orange-400 mt-2">Required filament type not found in printer.</p>
        {/if}
      {/if}
    </div>
  {/if}
</div>
