<script lang="ts">
  import {
    CheckCircle,
    XCircle,
    SkipForward,
    ListOrdered,
    ArrowUp,
    ArrowDown,
    ChevronDown,
    ChevronRight,
    Package,
    PackageOpen,
    Ban,
  } from '@lucide/svelte';
  import { type PrintQueueItem, type Permission } from '../../../api/client';
  import CompactHistoryRow from './CompactHistoryRow.svelte';
  import Button from '../../Button.svelte';
  import { type TimeFormat, formatRelativeTime } from '../../../utils/date';
  import { groupRows } from './queue';

  interface HistorySectionProps {
    items: PrintQueueItem[];
    sortBy: 'date' | 'name' | 'printer';
    sortAsc: boolean;
    onSortByChange: (v: 'date' | 'name' | 'printer') => void;
    onSortAscToggle: () => void;
    onRemove: (item: PrintQueueItem) => void;
    onRequeue: (item: PrintQueueItem) => void;
    timeFormat: TimeFormat;
    batchCollapsed: Record<number, boolean>;
    toggleBatchCollapsed: (id: number) => void;
    hasPermission: (p: Permission) => boolean;
    canModify: (resource: 'queue', action: 'update' | 'delete', createdById?: number | null) => boolean;
    t: (key: string, options?: Record<string, unknown>) => string;
  }
  let {
    items,
    sortBy,
    sortAsc,
    onSortByChange,
    onSortAscToggle,
    onRemove,
    onRequeue,
    timeFormat,
    batchCollapsed,
    toggleBatchCollapsed,
    hasPermission,
    canModify,
    t,
  }: HistorySectionProps = $props();
  const rows = $derived(groupRows(items, t('queue.batch.defaultName'), 50));
</script>

{#if items.length === 0}
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow p-12 text-center border-dashed"
  >
    <ListOrdered class="w-16 h-16 text-bambu-gray mx-auto mb-4 opacity-50" />
    <h3 class="text-xl font-medium text-white mb-2">{t('queue.history.emptyTitle')}</h3>
    <p class="text-bambu-gray max-w-md mx-auto">{t('queue.history.emptyDescription')}</p>
  </div>
{:else}
  <div>
    <div class="flex flex-wrap items-center justify-between gap-2 mb-3 sm:mb-4">
      <h2 class="text-base sm:text-lg font-semibold text-white flex items-center gap-2">
        {t('queue.sections.history')}
        <span class="text-xs sm:text-sm font-normal text-bambu-gray">
          ({t('queue.itemCount', { count: items.length })})
        </span>
      </h2>
      <div class="flex items-center gap-2">
        <select
          aria-label={t('queue.sections.history')}
          class="px-2 sm:px-3 py-1.5 text-xs sm:text-sm bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          value={sortBy}
          onchange={(e) => onSortByChange(e.currentTarget.value as 'date' | 'name' | 'printer')}
        >
          <option value="date">{t('queue.sort.byDate')}</option>
          <option value="name">{t('queue.sort.byName')}</option>
          <option value="printer">{t('queue.sort.byPrinter')}</option>
        </select>
        <Button
          variant="ghost"
          size="sm"
          onclick={onSortAscToggle}
          title={sortAsc ? t('queue.sort.ascendingOldest') : t('queue.sort.descendingNewest')}
          class="px-2"
        >
          {#if sortAsc}
            <ArrowUp class="w-4 h-4" />
          {:else}
            <ArrowDown class="w-4 h-4" />
          {/if}
        </Button>
      </div>
    </div>
    <div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-2">
      {#each rows as row (row.kind === 'item' ? row.item.id : 'batch-' + row.batchId)}
        {#if row.kind === 'item'}
          <CompactHistoryRow
            item={row.item}
            onRemove={() => onRemove(row.item)}
            onRequeue={() => onRequeue(row.item)}
            {timeFormat}
            {hasPermission}
            {canModify}
            {t}
          />
        {:else}
          {@const collapsed = batchCollapsed[row.batchId] ?? true}
          {@const completed = row.items.filter((i) => i.status === 'completed').length}
          {@const failed = row.items.filter((i) => i.status === 'failed').length}
          {@const skipped = row.items.filter((i) => i.status === 'skipped').length}
          {@const cancelled = row.items.filter((i) => i.status === 'cancelled').length}
          {@const latest = row.items
            .map((i) => i.completed_at || i.created_at)
            .filter((v): v is string => !!v)
            .sort()
            .at(-1)}
          <div
            class="md:col-span-2 xl:col-span-3 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary border-l-[3px] border-l-cyan-400"
          >
            <button
              onclick={() => toggleBatchCollapsed(row.batchId)}
              class="w-full flex items-center gap-2 sm:gap-3 px-3 py-2 hover:bg-bambu-dark/30 transition-colors text-left"
              title={collapsed ? t('queue.batch.expand') : t('queue.batch.collapse')}
            >
              {#if collapsed}
                <ChevronRight class="w-4 h-4 text-bambu-gray shrink-0" />
              {:else}
                <ChevronDown class="w-4 h-4 text-bambu-gray shrink-0" />
              {/if}
              {#if collapsed}
                <Package class="w-5 h-5 text-cyan-700 dark:text-cyan-300 shrink-0" />
              {:else}
                <PackageOpen class="w-5 h-5 text-cyan-700 dark:text-cyan-300 shrink-0" />
              {/if}
              <span class="text-sm text-white font-medium truncate min-w-0 flex-1">{row.batchName}</span>
              <div class="flex items-center gap-2 text-xs text-bambu-gray shrink-0">
                {#if completed > 0}
                  <span class="flex items-center gap-1 text-emerald-700 dark:text-emerald-400">
                    <CheckCircle class="w-3 h-3" />
                    {completed}
                  </span>
                {/if}
                {#if failed > 0}
                  <span class="flex items-center gap-1 text-red-700 dark:text-red-400">
                    <XCircle class="w-3 h-3" />
                    {failed}
                  </span>
                {/if}
                {#if skipped > 0}
                  <span class="flex items-center gap-1 text-orange-700 dark:text-orange-400">
                    <SkipForward class="w-3 h-3" />
                    {skipped}
                  </span>
                {/if}
                {#if cancelled > 0}
                  <span class="flex items-center gap-1 text-gray-400">
                    <Ban class="w-3 h-3" />
                    {cancelled}
                  </span>
                {/if}
                <span title={latest ?? undefined}>
                  {#if latest}
                    {formatRelativeTime(latest, timeFormat, t)}
                  {/if}
                </span>
              </div>
            </button>
            {#if !collapsed}
              <div
                class="border-t border-bambu-dark-tertiary bg-black/20 p-2 grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-2"
              >
                {#each row.items as child (child.id)}
                  <CompactHistoryRow
                    item={child}
                    onRemove={() => onRemove(child)}
                    onRequeue={() => onRequeue(child)}
                    {timeFormat}
                    {hasPermission}
                    {canModify}
                    {t}
                  />
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      {/each}
    </div>
  </div>
{/if}
