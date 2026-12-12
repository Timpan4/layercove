<script lang="ts">
  import {
    AlertTriangle,
    ShoppingCart,
    X,
    Package,
    Trash2,
    BarChart2,
    CreditCard,
    PackageCheck,
    Download,
    RotateCcw,
  } from '@lucide/svelte';
  import { api, type ShoppingListItem } from '../../../api/client';
  import CartLogisticsRow from './CartLogisticsRow.svelte';
  import { createMutation, queryClient } from './query.svelte';

  import { t as translations } from '../../i18n';
  import { type SkuForecast, skuKey, addDays, formatDate } from './ForecastPanelTypes';

  let {
    items,
    forecasts,
    globalLeadTime,
    canWrite,
    onClose,
    onRemove,
    onClear,
  }: {
    items: ShoppingListItem[];
    forecasts: SkuForecast[];
    globalLeadTime: number;
    canWrite: boolean;
    onClose: () => void;
    onRemove: (id: number) => void;
    onClear: () => void;
  } = $props();
  const t = $derived($translations);
  let view = $state.raw<'list' | 'logistics'>('list');
  const statusMutation = createMutation({
    mutationFn: async ({
      id,
      status,
      item,
      avgSpoolG,
    }: {
      id: number;
      status: 'pending' | 'purchased' | 'received';
      item?: ShoppingListItem;
      avgSpoolG?: number;
    }) => {
      await api.updateShoppingListStatus(id, status);
      if (status === 'received' && item) {
        // Add received spools to stock category
        const spoolWeight = avgSpoolG ?? 1000;
        const spoolBase: Parameters<typeof api.bulkCreateSpools>[0] = {
          material: item.material,
          subtype: item.subtype,
          brand: item.brand,
          label_weight: spoolWeight,
          core_weight: 0,
          core_weight_catalog_id: null,
          color_name: item.color_name,
          rgba: null,
          extra_colors: null,
          effect_type: null,
          nozzle_temp_min: null,
          nozzle_temp_max: null,
          note: item.note ?? null,
          tag_uid: null,
          tray_uuid: null,
          data_origin: 'manual',
          tag_type: null,
          cost_per_kg: null,
          last_scale_weight: null,
          last_weighed_at: null,
          weight_used: 0,
          slicer_filament: null,
          slicer_filament_name: null,
          added_full: null,
          last_used: null,
          encode_time: null,
          category: 'Stock',
          low_stock_threshold_pct: null,
        };
        await api.bulkCreateSpools(spoolBase, item.quantity_spools);
        await api.removeFromShoppingList(id);
      }
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['shopping-list'] });
      queryClient.invalidateQueries({ queryKey: ['spools'] });
    },
  });
  // Build a forecast lookup keyed by (material||subtype||brand)
  const forecastMap = $derived.by(() => {
    const m = new Map<string, SkuForecast>();
    for (const f of forecasts) m.set(f.group.key, f);
    return m;
  });
  // Resolve a forecast for each cart item
  const cartForecasts = $derived.by(() =>
    items.map((item) => ({
      item,
      forecast: forecastMap.get(skuKey(item.material, item.subtype, item.brand, item.color_name)) ?? null,
    })),
  );
  // Items where stock break before replenishment is detected
  const breakAlerts = $derived.by(() =>
    cartForecasts.filter(({ forecast: f }) => {
      if (!f || f.dailyRateG === null) return false;
      // Stock runs out before the lead time window ends
      return f.stockBreakAlert || (f.daysRemaining !== null && f.daysRemaining <= f.effectiveLeadTimeDays);
    }),
  );
  function downloadCsv() {
    const headers = [
      t('forecast.qty'),
      t('forecast.material'),
      t('inventory.brand'),
      t('inventory.subtype'),
      t('inventory.color'),
      `${t('forecast.weight')} (g)`,
      `${t('forecast.leadTime')} (d)`,
      t('forecast.expectedRestock'),
      t('forecast.status'),
      t('forecast.note'),
    ];
    const rows = items.map((i) => {
      const f = forecastMap.get(skuKey(i.material, i.subtype, i.brand, i.color_name)) ?? null;
      const avgSpoolG = f && f.totalSpools > 0 ? f.totalLabelG / f.totalSpools : 1000;
      const totalWeightG = Math.round(i.quantity_spools * avgSpoolG);
      const lt = f?.effectiveLeadTimeDays ?? globalLeadTime ?? 0;
      const restock = lt > 0 ? formatDate(addDays(new Date(), lt)) : '';
      return [
        i.quantity_spools,
        i.material,
        i.brand ?? '',
        i.subtype ?? '',
        i.color_name ?? '',
        totalWeightG,
        lt || '',
        restock,
        i.status,
        i.note ?? '',
      ]
        .map((v) => `"${String(v).replace(/"/g, '""')}"`)
        .join(',');
    });
    const csv = [headers.join(','), ...rows].join('\n');
    const blob = new Blob([csv], { type: 'text/csv' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `shopping-list-${new Date().toISOString().slice(0, 10)}.csv`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 100);
  }
</script>

<div class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary">
  <div
    class="flex items-center justify-between px-4 py-3 border-b border-bambu-dark-tertiary bg-bambu-dark-tertiary/30"
  >
    <div class="flex items-center gap-3">
      <ShoppingCart class="w-4 h-4 text-bambu-green" />
      <h3 class="text-sm font-semibold text-white">{t('forecast.shoppingList')}</h3>
      <span class="text-xs text-bambu-gray">{t('forecast.shoppingListItems', { count: items.length })}</span>

      {#if items.length > 0}<div class="flex bg-bambu-dark-tertiary rounded-md p-0.5 ml-1">
          <button
            onclick={() => (view = 'list')}
            class={`flex items-center gap-1.5 px-2 py-0.5 text-xs font-medium rounded transition-colors ${view === 'list' ? 'bg-bambu-dark-secondary text-white shadow' : 'text-bambu-gray hover:text-white'}`}
          >
            <Package class="w-3 h-3" />
            {t('forecast.listView')}
          </button>
          <button
            onclick={() => (view = 'logistics')}
            class={`flex items-center gap-1.5 px-2 py-0.5 text-xs font-medium rounded transition-colors ${view === 'logistics' ? 'bg-bambu-dark-secondary text-white shadow' : 'text-bambu-gray hover:text-white'}`}
          >
            <BarChart2 class="w-3 h-3" />
            {t('forecast.logisticsView')}
            {#if breakAlerts.length > 0}<span
                class="w-3.5 h-3.5 rounded-full bg-red-500 text-white text-[9px] font-bold flex items-center justify-center"
              >
                {breakAlerts.length}
              </span>{/if}
          </button>
        </div>{/if}
    </div>
    <div class="flex items-center gap-2">
      {#if items.length > 0}
        <button
          onclick={downloadCsv}
          class="flex items-center gap-1.5 text-xs text-bambu-gray hover:text-white transition-colors px-2 py-1 rounded border border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary"
        >
          <Download class="w-3 h-3" />
          {t('forecast.downloadCsv')}
        </button>
        {#if canWrite}<button
            onclick={onClear}
            class="text-xs text-red-700 dark:text-red-400 hover:text-red-800 dark:hover:text-red-300 transition-colors px-2 py-1 rounded border border-red-200 dark:border-red-500/20 hover:bg-red-50 dark:hover:bg-red-500/10"
          >
            {t('forecast.clearAll')}
          </button>{/if}
      {/if}
      <button
        aria-label={t('common.close')}
        onclick={onClose}
        class="p-1 text-bambu-gray hover:text-white transition-colors"><X class="w-4 h-4" /></button
      >
    </div>
  </div>
  {#if items.length === 0}<div class="flex flex-col items-center py-8 text-bambu-gray">
      <Package class="w-8 h-8 mb-2 opacity-30" />
      <p class="text-sm">{t('forecast.shoppingListEmpty')}</p>
    </div>{:else if view === 'list'}<div class="overflow-x-auto">
      <table class="w-full">
        <thead>
          <tr class="border-b border-bambu-dark-tertiary bg-bambu-dark-tertiary/20">
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.qty')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.material')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.weight')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.leadTime')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.expectedRestock')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.status')}</th
            >
            <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.note')}</th
            >
            <th class="px-4 py-2 text-right text-xs font-medium text-bambu-gray uppercase tracking-wide"
              >{t('forecast.actions')}</th
            >
          </tr>
        </thead>
        <tbody class="divide-y divide-bambu-dark-tertiary">
          {#each items as item}
            {@const lbl = [item.brand, item.material, item.subtype, item.color_name]
              .filter(Boolean)
              .join(' ')}
            {@const hasBreak = breakAlerts.some((a) => a.item.id === item.id)}
            {@const f =
              forecastMap.get(skuKey(item.material, item.subtype, item.brand, item.color_name)) ?? null}
            {@const avgSpoolG = f && f.totalSpools > 0 ? f.totalLabelG / f.totalSpools : 1000}
            {@const totalWeightG = Math.round(item.quantity_spools * avgSpoolG)}
            {@const lt = f?.effectiveLeadTimeDays ?? globalLeadTime ?? 0}
            {@const restockDate = lt > 0 ? addDays(new Date(), lt) : null}
            {@const isPurchased = item.status === 'purchased' || item.status === 'received'}
            {@const isReceived = item.status === 'received'}
            {@const isMutating = statusMutation.isPending}
            <tr
              class={`hover:bg-bambu-dark-tertiary/30 transition-colors ${hasBreak && !isPurchased ? 'bg-red-500/5' : ''}`}
            >
              <td class="px-4 py-2.5">
                <span class="text-sm font-semibold text-bambu-green">{item.quantity_spools}×</span>
              </td>

              <td class="px-4 py-2.5">
                <div class="flex items-center gap-2">
                  <span class="text-sm text-white">{lbl}</span>
                  {#if hasBreak && !isPurchased}<AlertTriangle
                      class="w-3.5 h-3.5 text-red-600 dark:text-red-400 flex-shrink-0"
                      aria-label={t('forecast.stockBreakBefore')}
                    />{/if}
                </div>
              </td>

              <td class="px-4 py-2.5">
                <span class="text-sm text-white">
                  {totalWeightG >= 1000 ? `${(totalWeightG / 1000).toFixed(1)}kg` : `${totalWeightG}g`}
                </span>
              </td>

              <td class="px-4 py-2.5">
                <span class="text-sm text-bambu-gray">{lt > 0 ? `${lt}d` : '—'}</span>
              </td>

              <td class="px-4 py-2.5">
                <span class="text-sm text-bambu-gray">
                  {restockDate ? formatDate(restockDate) : '—'}
                </span>
              </td>

              <td class="px-4 py-2.5">
                <span
                  class={`inline-flex items-center px-2 py-0.5 rounded text-xs font-medium ${
                    isReceived
                      ? 'bg-bambu-green/20 text-bambu-green'
                      : isPurchased
                        ? 'bg-blue-100 dark:bg-blue-400/20 text-blue-700 dark:text-blue-400'
                        : 'bg-bambu-dark-tertiary text-bambu-gray'
                  }`}
                >
                  {isReceived
                    ? t('forecast.received')
                    : isPurchased
                      ? t('forecast.purchased')
                      : t('forecast.pending')}
                </span>
              </td>

              <td class="px-4 py-2.5">
                <span class="text-xs text-bambu-gray">{item.note || '—'}</span>
              </td>

              <td class="px-4 py-2.5">
                <div class="flex items-center justify-end gap-1">
                  {#if canWrite}
                    <button
                      onclick={() =>
                        statusMutation.mutate({ id: item.id, status: isPurchased ? 'pending' : 'purchased' })}
                      disabled={isMutating || isReceived}
                      title={isPurchased ? t('forecast.resetToPending') : t('forecast.markPurchased')}
                      class={`p-1.5 rounded transition-colors disabled:opacity-30 ${
                        isPurchased
                          ? 'text-blue-600 dark:text-blue-400 hover:text-blue-700 dark:hover:text-blue-300'
                          : 'text-blue-600/50 dark:text-blue-400/50 hover:text-blue-600 dark:hover:text-blue-400'
                      }`}
                    >
                      {#if isPurchased}<RotateCcw class="w-4 h-4" />{:else}<CreditCard class="w-4 h-4" />{/if}
                    </button>

                    <button
                      onclick={() =>
                        statusMutation.mutate({ id: item.id, status: 'received', item, avgSpoolG })}
                      disabled={isMutating || !isPurchased || isReceived}
                      title={t('forecast.markReceived')}
                      class="p-1.5 rounded transition-colors text-bambu-green/50 hover:text-bambu-green disabled:opacity-30"
                    >
                      <PackageCheck class="w-4 h-4" />
                    </button>

                    <button
                      onclick={() => onRemove(item.id)}
                      class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors"
                      title={t('forecast.remove')}
                    >
                      <Trash2 class="w-3.5 h-3.5" />
                    </button>
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>{:else}<div class="divide-y divide-bambu-dark-tertiary">
      {#each cartForecasts.filter(({ item }) => item.status !== 'received') as { item, forecast } (item.id)}
        <CartLogisticsRow {item} {forecast} {globalLeadTime} {canWrite} onRemove={() => onRemove(item.id)} />
      {/each}
    </div>{/if}
</div>
