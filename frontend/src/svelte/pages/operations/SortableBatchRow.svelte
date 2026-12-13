<script lang="ts">
  import {
    Clock,
    GripVertical,
    Timer,
    Check,
    Weight,
    ChevronDown,
    ChevronRight,
    Package,
    PackageOpen,
    Ungroup,
  } from '@lucide/svelte';
  import { type PrintQueueItem } from '../../../api/client';
  import type { Snippet } from 'svelte';
  import type { Permission } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { getQueueDrag } from './queueDrag.svelte';
  import { formatDuration } from '../../../utils/date';
  import { type QueueRow, formatWeight } from './queue';

  let {
    batchRow,
    collapsed,
    onToggleBatch,
    onUngroup,
    queueItem,
    selectedItems,
    handleToggleSelect,
    hasPermission,
    t,
    agg,
  }: {
    batchRow: Extract<QueueRow, { kind: 'batch' }>;
    collapsed: boolean;
    onToggleBatch: () => void;
    onUngroup: () => void;
    queueItem: Snippet<[PrintQueueItem]>;
    selectedItems: number[];
    handleToggleSelect: (id: number) => void;
    hasPermission: (p: Permission) => boolean;
    t: (key: string, options?: Record<string, unknown>) => string;
    agg: { count: number; time: number; weight: number };
  } = $props();
  const canReorder = $derived(hasPermission('queue:reorder'));
  const drag = getQueueDrag();
  const dragId = $derived('batch-' + batchRow.batchId);
  const isDragging = $derived(drag.active === dragId);
  const allChildIds = $derived(batchRow.items.map((i) => i.id));
  const allSelected = $derived(allChildIds.length > 0 && allChildIds.every((id) => selectedItems.includes(id)));
  const childStatuses = $derived(new Set(batchRow.items.map((i) => i.status)));
  const rollupStatus: PrintQueueItem['status'] = $derived(
    childStatuses.has('failed') ? 'failed' : childStatuses.has('printing') ? 'printing' : 'pending',
  );
  const pendingChildren = $derived(batchRow.items.filter((i) => i.status === 'pending').length);
</script>

<div
  {...drag.target(dragId)}
  class:ring-2={drag.over === dragId}
  class:ring-bambu-green={drag.over === dragId}
  class={`bg-bambu-dark-secondary rounded-xl border border-l-[3px] border-l-cyan-400 border-bambu-dark-tertiary overflow-hidden ${
    isDragging ? 'opacity-50 scale-[1.01] shadow-xl z-50' : ''
  }`}
>
  <div class="flex items-center gap-2 sm:gap-3 p-3 sm:p-4">
    <button
      onclick={(e) => {
        e.stopPropagation();
        allChildIds.forEach((id) => {
          if (allSelected && selectedItems.includes(id)) {
            handleToggleSelect(id);
          } else if (!allSelected && !selectedItems.includes(id)) {
            handleToggleSelect(id);
          }
        });
      }}
      class={`hidden sm:flex items-center justify-center w-6 h-6 rounded border transition-colors shrink-0 ${
        allSelected
          ? 'bg-bambu-green border-bambu-green text-white'
          : 'border-white/30 bg-black/30 hover:border-bambu-green/50'
      }`}
      title={allSelected ? t('queue.bulkEdit.deselectAll') : t('queue.bulkEdit.selectAll')}
    >
      {#if allSelected}
        <Check class="w-4 h-4" />
      {/if}
    </button>
    {#if canReorder}
      <button
        {...drag.handle(dragId)}
        aria-label={t('queue.batch.dragGroup', { defaultValue: 'Drag group' })}
        class="hidden sm:flex items-center justify-center w-8 h-8 rounded-lg bg-bambu-dark cursor-grab active:cursor-grabbing hover:bg-bambu-dark-tertiary transition-colors touch-manipulation shrink-0"
        title={t('queue.batch.dragGroup', { defaultValue: 'Drag group' })}
      >
        <GripVertical class="w-4 h-4 text-bambu-gray" />
      </button>
    {/if}
    <button
      onclick={onToggleBatch}
      aria-expanded={!collapsed}
      class="flex items-center justify-center w-8 h-8 rounded-lg bg-bambu-dark hover:bg-bambu-dark-tertiary transition-colors shrink-0"
      title={collapsed ? t('queue.batch.expand') : t('queue.batch.collapse')}
    >
      {#if collapsed}
        <ChevronRight class="w-4 h-4 text-bambu-gray" />
      {:else}
        <ChevronDown class="w-4 h-4 text-bambu-gray" />
      {/if}
    </button>
    <div class="w-10 h-10 sm:w-12 sm:h-12 flex-shrink-0 bg-bambu-dark rounded-lg flex items-center justify-center">
      {#if collapsed}
        <Package class="w-5 h-5 text-cyan-700 dark:text-cyan-300" />
      {:else}
        <PackageOpen class="w-5 h-5 text-cyan-700 dark:text-cyan-300" />
      {/if}
    </div>
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2 mb-1">
        <p class="text-sm sm:text-base text-white font-medium truncate">{batchRow.batchName}</p>
        <span
          class="flex-shrink-0 px-1.5 py-0.5 text-[10px] sm:text-xs bg-cyan-100 dark:bg-cyan-500/15 text-cyan-700 dark:text-cyan-300 rounded border border-cyan-300 dark:border-cyan-500/30"
        >
          {t('queue.batch.label', { count: agg.count })}
        </span>
      </div>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs sm:text-sm text-bambu-gray">
        {#if agg.time > 0}
          <span class="flex items-center gap-1 sm:gap-1.5">
            <Timer class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
            {formatDuration(agg.time)}
          </span>
        {/if}
        {#if agg.weight > 0}
          <span class="flex items-center gap-1 sm:gap-1.5">
            <Weight class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
            {formatWeight(agg.weight)}
          </span>
        {/if}
        {#if pendingChildren > 0 && rollupStatus === 'pending'}
          <span class="flex items-center gap-1 sm:gap-1.5 text-yellow-700 dark:text-yellow-400">
            <Clock class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
            {t('queue.batch.pendingCount', { count: pendingChildren })}
          </span>
        {/if}
      </div>
    </div>
    <div class="flex items-center gap-1 shrink-0">
      <Button
        variant="ghost"
        size="sm"
        onclick={onUngroup}
        title={t('queue.batch.ungroup')}
        class="text-cyan-700 dark:text-cyan-300 hover:text-cyan-900 dark:hover:text-cyan-200 hover:bg-cyan-50 dark:hover:bg-cyan-500/10 p-1.5 sm:p-2"
      >
        <Ungroup class="w-4 h-4" />
      </Button>
    </div>
  </div>
  {#if !collapsed}
    <div class="border-t border-bambu-dark-tertiary bg-black/20 p-2 sm:p-3 space-y-2">
      {#each batchRow.items as child (child.id)}
        {@render queueItem(child)}
      {/each}
    </div>
  {/if}
</div>
