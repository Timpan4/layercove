<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';
  import { type InventorySpool, type SpoolCatalogEntry } from '../../../api/client';
  import { type DateFormat } from '../../../utils/date';
  import SpoolTableRow from './SpoolTableRow.svelte';
  import InventoryCell from './InventoryCell.svelte';
  import { type TFn, type LocationDisplay } from './InventoryPageTypes';

  let {
    spools,
    headerSpool,
    remaining,
    pct,
    isExpanded,
    onToggle,
    onEdit,
    onCopy,
    onRestore,
    onArchive,
    onDelete,
    onPrintLabel,
    onResetConsumedCounter,
    visibleColumns,
    assignmentMap,
    catalogMap,
    currencySymbol,
    dateFormat,
    t,
    onSyncWeight,
    selectedIds,
    onToggleSelected,
    onToggleGroupSelected,
  }: {
    spools: InventorySpool[];
    // Aggregate of all members (summed quantities, shared identity) — rendered
    // in the collapsed header row so it shows group totals (#1368).
    headerSpool: InventorySpool;
    remaining: number;
    pct: number;
    isExpanded: boolean;
    onToggle: () => void;
    onEdit: (spool: InventorySpool) => void;
    onCopy?: (spool: InventorySpool) => void;
    onRestore: (id: number) => void;
    onArchive: (id: number) => void;
    onDelete: (id: number) => void;
    onPrintLabel?: (spoolId: number) => void;
    onResetConsumedCounter?: (id: number) => void;
    visibleColumns: string[];
    assignmentMap: Record<number, LocationDisplay>;
    catalogMap: Record<number, SpoolCatalogEntry>;
    currencySymbol: string;
    dateFormat: DateFormat;
    t: TFn;
    onSyncWeight?: (spool: InventorySpool) => void;
    selectedIds?: Set<number>;
    onToggleSelected?: (id: number) => void;
    onToggleGroupSelected?: (ids: number[], select: boolean) => void;
  } = $props();
  const allMembersSelected = $derived(!!selectedIds && spools.every((s) => selectedIds.has(s.id)));
  // The scale reading belongs to one physical spool, so compare it against that
  // spool rather than the summed header totals.
  const headerCellSpool = (colId: string) => (colId === 'weight_check' ? spools[0] : headerSpool);
</script>

<tr
  class="border-b border-bambu-dark-tertiary/50 hover:bg-bambu-dark-tertiary/30 transition-colors cursor-pointer bg-bambu-green/5"
  onclick={onToggle}
>
  <td class="w-10 px-3 py-3" onclick={(e) => e.stopPropagation()}>
    {#if onToggleGroupSelected}<input
        type="checkbox"
        class="h-4 w-4 cursor-pointer"
        aria-label={t('inventory.bulk.selectGroup')}
        checked={allMembersSelected}
        onchange={(e) =>
          onToggleGroupSelected(
            spools.map((s) => s.id),
            e.currentTarget.checked,
          )}
      />{/if}
  </td>
  {#each visibleColumns as colId, idx (colId)}
    <td class="py-3 px-4">
      {#if idx === 0}<div class="flex items-center gap-2">
          <button type="button" aria-expanded={isExpanded}
            aria-label={`${t(isExpanded ? 'common.collapse' : 'common.expand')} ${headerSpool.material}`}
            onclick={(event) => { event.stopPropagation(); onToggle(); }}>
            <ChevronDown
              class={`w-4 h-4 text-bambu-gray transition-transform ${isExpanded ? '' : '-rotate-90'}`}
            />
          </button>
          <InventoryCell
            {colId}
            {...{
              spool: headerCellSpool(colId),
              remaining,
              pct,
              assignmentMap,
              catalogMap,
              currencySymbol,
              dateFormat,
              t,
              onSyncWeight,
            }}
          />
        </div>{:else if colId === 'id'}<span
          class="text-xs font-medium bg-bambu-green/20 text-bambu-green px-2 py-0.5 rounded-full"
        >
          {t('inventory.groupedSpools', { count: spools.length })}
        </span>{:else}<InventoryCell
          {colId}
          {...{
            spool: headerCellSpool(colId),
            remaining,
            pct,
            assignmentMap,
            catalogMap,
            currencySymbol,
            dateFormat,
            t,
            onSyncWeight,
          }}
        />{/if}
    </td>
  {/each}
  <td class="py-3 px-4">
    <span class="text-xs text-bambu-gray">
      {spools.map((s) => `#${s.id}`).join(', ')}
    </span>
  </td>
</tr>

{#if isExpanded}{#each spools as spool}
    {@const r = Math.max(0, spool.label_weight - spool.weight_used)}
    {@const p = spool.label_weight > 0 ? (r / spool.label_weight) * 100 : 0}
    <SpoolTableRow
      {spool}
      remaining={r}
      pct={p}
      isSelected={selectedIds?.has(spool.id)}
      onToggleSelected={onToggleSelected ? () => onToggleSelected(spool.id) : undefined}
      onEdit={() => onEdit(spool)}
      onCopy={onCopy ? () => onCopy(spool) : undefined}
      onRestore={() => onRestore(spool.id)}
      onArchive={() => onArchive(spool.id)}
      onDelete={() => onDelete(spool.id)}
      onPrintLabel={onPrintLabel ? () => onPrintLabel(spool.id) : undefined}
      onResetConsumedCounter={onResetConsumedCounter ? () => onResetConsumedCounter(spool.id) : undefined}
      {visibleColumns}
      {assignmentMap}
      {catalogMap}
      {currencySymbol}
      {dateFormat}
      {t}
      {onSyncWeight}
    />
  {/each}{/if}
