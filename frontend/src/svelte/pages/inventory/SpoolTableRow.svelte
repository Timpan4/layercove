<script lang="ts">
  import { Trash2, Archive, RotateCcw, Edit2, Printer, Copy, Eraser } from '@lucide/svelte';
  import { type InventorySpool, type SpoolCatalogEntry } from '../../../api/client';
  import { type DateFormat } from '../../../utils/date';
  import InventoryCell from './InventoryCell.svelte';
  import { type TFn, type LocationDisplay } from './InventoryPageTypes';

  let {
    spool,
    remaining,
    pct,
    isSelected,
    onToggleSelected,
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
  }: {
    spool: InventorySpool;
    remaining: number;
    pct: number;
    isSelected?: boolean;
    onToggleSelected?: () => void;
    onEdit: () => void;
    onCopy?: () => void;
    onRestore: () => void;
    onArchive: () => void;
    onDelete: () => void;
    onPrintLabel?: () => void;
    onResetConsumedCounter?: () => void;
    visibleColumns: string[];
    assignmentMap: Record<number, LocationDisplay>;
    catalogMap: Record<number, SpoolCatalogEntry>;
    currencySymbol: string;
    dateFormat: DateFormat;
    t: TFn;
    onSyncWeight?: (spool: InventorySpool) => void;
  } = $props();
</script>

<tr
  class={`border-b border-bambu-dark-tertiary/50 hover:bg-bambu-dark-tertiary/30 transition-colors cursor-pointer ${
    spool.archived_at ? 'opacity-50' : ''
  } ${isSelected ? 'bg-bambu-green/10' : ''}`}
  onclick={onEdit}
>
  <td class="w-10 px-3 py-3" onclick={(e) => e.stopPropagation()}>
    {#if onToggleSelected}<input
        type="checkbox"
        class="h-4 w-4 cursor-pointer"
        aria-label={t('inventory.bulk.selectRow')}
        checked={!!isSelected}
        onchange={onToggleSelected}
      />{/if}
  </td>
  {#each visibleColumns as colId (colId)}
    <td class="py-3 px-4">
      <InventoryCell
        {colId}
        {...{ spool, remaining, pct, assignmentMap, catalogMap, currencySymbol, dateFormat, t, onSyncWeight }}
      />
    </td>
  {/each}
  <td class="py-3 px-4" onclick={(e) => e.stopPropagation()}>
    <div class="flex items-center justify-end gap-1">
      <button
        onclick={onEdit}
        class="p-1.5 text-bambu-gray hover:text-white rounded transition-colors"
        title={t('common.edit')}
      >
        <Edit2 class="w-4 h-4" />
      </button>
      {#if onCopy}<button
          onclick={onCopy}
          class="p-1.5 text-bambu-gray hover:text-bambu-green rounded transition-colors"
          title={t('inventory.copySpool')}
        >
          <Copy class="w-4 h-4" />
        </button>{/if}
      {#if onPrintLabel}<button
          onclick={onPrintLabel}
          class="p-1.5 text-bambu-gray hover:text-white rounded transition-colors"
          title={t('inventory.labels.printOne')}
        >
          <Printer class="w-4 h-4" />
        </button>{/if}
      {#if onResetConsumedCounter && spool.weight_used > 0}<button
          onclick={onResetConsumedCounter}
          class="p-1.5 text-bambu-gray hover:text-orange-600 dark:hover:text-orange-400 rounded transition-colors"
          title={t('inventory.resetConsumedCounterTooltip')}
        >
          <Eraser class="w-4 h-4" />
        </button>{/if}
      {#if spool.archived_at}<button
          onclick={onRestore}
          class="p-1.5 text-bambu-gray hover:text-bambu-green rounded transition-colors"
          title={t('inventory.restore')}
        >
          <RotateCcw class="w-4 h-4" />
        </button>{:else}<button
          onclick={onArchive}
          class="p-1.5 text-bambu-gray hover:text-yellow-600 dark:hover:text-yellow-400 rounded transition-colors"
          title={t('inventory.archive')}
        >
          <Archive class="w-4 h-4" />
        </button>{/if}
      <button
        onclick={onDelete}
        class="p-1.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 rounded transition-colors"
        title={t('common.delete')}
      >
        <Trash2 class="w-4 h-4" />
      </button>
    </div>
  </td>
</tr>
