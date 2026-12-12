<script lang="ts">
  import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight } from '@lucide/svelte';

  let {
    pageIndex,
    pageSize,
    totalRows,
    totalPages,
    onPageChange,
    onPageSizeChange,
    t,
  }: {
    pageIndex: number;
    pageSize: number;
    totalRows: number;
    totalPages: number;
    onPageChange: (page: number) => void;
    onPageSizeChange: (size: number) => void;
    t: (key: string) => string;
  } = $props();
  const isShowAll = $derived(pageSize === -1);
  const effectiveSize = $derived(isShowAll ? totalRows || 1 : pageSize);
</script>

{#if !(totalPages <= 1 && !isShowAll)}<div class="flex items-center justify-between pt-2 text-sm">
    <span class="text-bambu-gray">
      {#if isShowAll}{`${totalRows} ${totalRows !== 1 ? t('inventory.spools') : t('inventory.spool')}`}{:else}{t(
          'inventory.showing',
        )}
        {pageIndex * effectiveSize + 1}
        {t('inventory.to')}{' '}
        {Math.min((pageIndex + 1) * effectiveSize, totalRows)}{' '}
        {t('inventory.of')}
        {totalRows}
        {totalRows !== 1 ? t('inventory.spools') : t('inventory.spool')}{/if}
    </span>
    <div class="flex items-center gap-2">
      <span class="text-bambu-gray">{t('inventory.show')}</span>
      <select
        aria-label={t('inventory.show')}
        value={pageSize}
        onchange={(e) => onPageSizeChange(Number(e.currentTarget.value))}
        class="px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:border-bambu-green"
      >
        {#each [15, 30, 50, 100] as n (n)}
          <option value={n}>{n}</option>
        {/each}
        <option value={-1}>{t('inventory.all')}</option>
      </select>
      {#if !isShowAll}
        <button aria-label={t('common.firstPage')}
          onclick={() => onPageChange(0)}
          disabled={pageIndex === 0}
          class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
        >
          <ChevronsLeft class="w-4 h-4" />
        </button>
        <button aria-label={t('common.previous')}
          onclick={() => onPageChange(Math.max(0, pageIndex - 1))}
          disabled={pageIndex === 0}
          class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
        >
          <ChevronLeft class="w-4 h-4" />
        </button>
        <span class="text-bambu-gray px-2 whitespace-nowrap">
          {t('inventory.page')}
          {pageIndex + 1}
          {t('inventory.of')}
          {totalPages}
        </span>
        <button aria-label={t('common.next')}
          onclick={() => onPageChange(Math.min(totalPages - 1, pageIndex + 1))}
          disabled={pageIndex >= totalPages - 1}
          class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
        >
          <ChevronRight class="w-4 h-4" />
        </button>
        <button aria-label={t('common.lastPage')}
          onclick={() => onPageChange(totalPages - 1)}
          disabled={pageIndex >= totalPages - 1}
          class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
        >
          <ChevronsRight class="w-4 h-4" />
        </button>
      {/if}
    </div>
  </div>{/if}
