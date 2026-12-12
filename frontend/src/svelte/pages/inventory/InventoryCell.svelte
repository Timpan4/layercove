<script lang="ts">
  import { AlertTriangle, Check, RefreshCw } from '@lucide/svelte';
  import FilamentSwatch from './FilamentSwatch.svelte';
  import { resolveSpoolColorName } from './catalog';
  import { formatSlotLabel } from '../../../utils/amsHelpers';
  import { styles } from './styles';
  import { formatWeight, formatInventoryDate, type CellCtx } from './InventoryPageTypes';

  let {
    colId,
    spool,
    remaining,
    pct,
    assignmentMap,
    catalogMap,
    currencySymbol,
    dateFormat,
    t,
    onSyncWeight,
  }: CellCtx & { colId: string } = $props();
</script>

{#if colId === 'id'}
  <span class="text-sm font-medium text-white">{spool.id}</span>
{:else if colId === 'added_time'}
  <span class="text-sm text-bambu-gray">{formatInventoryDate(spool.created_at, dateFormat)}</span>
{:else if colId === 'encode_time'}
  <span class="text-sm text-bambu-gray">{formatInventoryDate(spool.encode_time, dateFormat)}</span>
{:else if colId === 'last_used_time'}
  <span class="text-sm text-bambu-gray"
    >{spool.last_used ? formatInventoryDate(spool.last_used, dateFormat) : 'Never'}</span
  >
{:else if colId === 'rgba'}
  <div class="flex items-center justify-center">
    <FilamentSwatch
      rgba={spool.rgba}
      extraColors={spool.extra_colors}
      effectType={spool.effect_type}
      effectSize="table"
      subtype={spool.subtype}
    />
  </div>
{:else if colId === 'material'}
  <span class="text-sm text-white">{spool.material}</span>
{:else if colId === 'subtype'}
  <span class="text-sm text-bambu-gray">{spool.subtype || '-'}</span>
{:else if colId === 'color_name'}
  <span class="text-sm text-bambu-gray">{resolveSpoolColorName(spool.color_name, spool.rgba) || '-'}</span>
{:else if colId === 'brand'}
  <span class="text-sm text-bambu-gray">{spool.brand || '-'}</span>
{:else if colId === 'slicer_filament'}
  <span class="text-sm text-bambu-gray" title={spool.slicer_filament || undefined}>
    {spool.slicer_filament_name || spool.slicer_filament || '-'}
  </span>
{:else if colId === 'location'}
  {@const assignment = assignmentMap[spool.id]}
  {#if !assignment}<span class="text-sm text-bambu-gray">-</span>{:else}{@const printerLabel =
      assignment.printer_name || `Printer ${assignment.printer_id}`}
    {@const isExternal = assignment.ams_id === 254 || assignment.ams_id === 255}
    {@const isHt = !isExternal && assignment.ams_id >= 128}
    {@const slotLabel = formatSlotLabel(assignment.ams_id, assignment.tray_id, isHt, isExternal)}
    <span
      class="inline-flex items-center px-1.5 py-0.5 rounded text-xs font-medium bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-400"
    >
      {printerLabel}
      {slotLabel}{assignment.ams_label ? ` (${assignment.ams_label})` : ''}
    </span>{/if}
{:else if colId === 'storage_location'}
  {#if !spool.storage_location}<span class="text-sm text-bambu-gray">-</span>{:else}<span
      class="inline-flex items-center px-1.5 py-0.5 rounded text-xs font-medium bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400"
    >
      {spool.storage_location}
    </span>{/if}
{:else if colId === 'label_weight'}
  <span class="text-sm text-white">{formatWeight(spool.label_weight)}</span>
{:else if colId === 'net'}
  <span class="text-sm text-white">{formatWeight(remaining)}</span>
{:else if colId === 'gross'}
  <span class="text-sm text-bambu-gray">{formatWeight(remaining + spool.core_weight)}</span>
{:else if colId === 'added_full'}
  <span class="text-sm text-bambu-gray"
    >{spool.added_full == null ? '-' : spool.added_full ? 'Yes' : 'No'}</span
  >
{:else if colId === 'used'}
  <span class="text-sm text-bambu-gray">{spool.weight_used > 0 ? formatWeight(spool.weight_used) : '-'}</span>
{:else if colId === 'printed_total'}
  <span class="text-sm text-bambu-gray/50">-</span>
{:else if colId === 'printed_since_weight'}
  <span class="text-sm text-bambu-gray/50">-</span>
{:else if colId === 'note'}
  <span class="text-sm text-bambu-gray max-w-[150px] truncate block" title={spool.note || undefined}
    >{spool.note || '-'}</span
  >
{:else if colId === 'pa_k'}
  {@const count = spool.k_profiles?.length ?? 0}
  {#if count === 0}<span class="text-sm text-bambu-gray">-</span>{:else}<span
      class="inline-flex items-center px-1.5 py-0.5 rounded text-xs font-medium bg-bambu-green/20 text-bambu-green"
    >
      K
    </span>{/if}
{:else if colId === 'tag_id'}
  {@const tag = spool.tag_uid || spool.tray_uuid}
  {#if !tag}<span class="text-sm text-bambu-gray/50">-</span>{:else}<span
      class="text-sm text-bambu-gray font-mono"
      title={tag}
    >
      {tag.length > 12 ? `${tag.slice(0, 6)}...${tag.slice(-4)}` : tag}
    </span>{/if}
{:else if colId === 'data_origin'}
  <span class="text-sm text-bambu-gray">{spool.data_origin || '-'}</span>
{:else if colId === 'tag_type'}
  <span class="text-sm text-bambu-gray">{spool.tag_type || '-'}</span>
{:else if colId === 'stock'}
  {#if !spool.slicer_filament}<span
      class="inline-flex items-center px-1.5 py-0.5 rounded text-xs font-medium bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400"
    >
      {t('inventory.stock')}
    </span>{:else}<span class="text-sm text-bambu-gray">-</span>{/if}
{:else if colId === 'remaining'}
  <div class="flex items-center gap-2">
    <div class="flex-1 h-2 bg-bambu-dark-tertiary rounded-full overflow-hidden">
      <div
        class={`h-full rounded-full ${pct > 50 ? 'bg-bambu-green' : pct > 20 ? 'bg-yellow-500' : 'bg-red-500'}`}
        use:styles={{ width: `${Math.min(pct, 100)}%` }}
      ></div>
    </div>
    <span class="text-xs text-bambu-gray min-w-[40px] text-right">{Math.round(remaining)}g</span>
  </div>
{:else if colId === 'spool_name'}
  {@const entry = spool.core_weight_catalog_id != null ? catalogMap[spool.core_weight_catalog_id] : undefined}
  <span class="text-sm text-bambu-gray">{entry?.name || '-'}</span>
{:else if colId === 'cost_per_kg'}
  <span class="text-sm text-bambu-gray">
    {spool.cost_per_kg != null ? `${currencySymbol}${spool.cost_per_kg.toFixed(2)}` : '-'}
  </span>
{:else if colId === 'weight_check'}
  {@const scaleWeight = spool.last_scale_weight}
  {#if scaleWeight == null}<span class="text-sm text-bambu-gray/50" title="No scale measurement">-</span
    >{:else}{@const { isMatch, tooltip } = (() => {
      const coreWeight = spool.core_weight || 0;
      const calculatedWeight = Math.max(0, spool.label_weight - spool.weight_used) + coreWeight;
      let difference: number;
      let isMatch: boolean;
      if (scaleWeight < coreWeight) {
        difference = scaleWeight - coreWeight;
        isMatch = true;
      } else {
        difference = scaleWeight - calculatedWeight;
        isMatch = Math.abs(difference) <= 50;
      }
      const diffStr = difference > 0 ? `+${Math.round(difference)}` : `${Math.round(difference)}`;
      const tooltip = isMatch
        ? `Scale: ${Math.round(scaleWeight)}g\nCalculated: ${Math.round(calculatedWeight)}g\nDifference: ${diffStr}g (within tolerance)`
        : `Scale: ${Math.round(scaleWeight)}g\nCalculated: ${Math.round(calculatedWeight)}g\nDifference: ${diffStr}g (mismatch!)`;
      return { isMatch, tooltip };
    })()}
    <div
      class={`flex items-center gap-1 text-sm font-medium ${isMatch ? 'text-green-700 dark:text-green-400' : 'text-yellow-700 dark:text-yellow-400'}`}
      title={tooltip}
    >
      <span>{Math.round(scaleWeight)}g</span>
      {#if isMatch}<Check class="w-3 h-3" />{:else}
        <AlertTriangle class="w-3 h-3" />
        {#if onSyncWeight}<button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              e.preventDefault();
              onSyncWeight(spool);
            }}
            class="p-1 hover:bg-bambu-green/20 rounded transition-colors text-bambu-green"
            title="Sync: trust scale weight and reset tracking"
          >
            <RefreshCw class="w-3.5 h-3.5" />
          </button>{/if}
      {/if}
    </div>{/if}
{/if}
