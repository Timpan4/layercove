<script lang="ts">
  import { AlertTriangle, TrendingDown, ShoppingCart, ChevronDown, ChevronUp, Lock } from '@lucide/svelte';
  import {
    api,
    type InventorySpool,
    type SpoolUsageRecord,
    type FilamentSkuSettings,
  } from '../../../api/client';
  import SortableTh from './SortableTh.svelte';
  import AlertBanner from './AlertBanner.svelte';
  import UsageChart from './UsageChart.svelte';
  import GlobalLeadTimeSetting from './GlobalLeadTimeSetting.svelte';
  import ForecastRow from './ForecastRow.svelte';
  import ShoppingListPanel from './ShoppingListPanel.svelte';
  import AddToCartModal from './AddToCartModal.svelte';
  import { createQuery, queryClient } from './query.svelte';
  import { hasPermission, hasAnyPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { t as translations } from '../../i18n';
  import {
    type SkuGroup,
    type SkuForecast,
    type SortKey,
    type SortDir,
    type ChartDays,
    Z_95,
    skuKey,
    addDays,
    computeHistoryRate,
    computeDeltaRate,
  } from './ForecastPanelTypes';

  let { spools }: { spools: InventorySpool[] } = $props();
  const t = $derived($translations);
  const canRead = $derived(hasPermission('inventory:forecast_read'));
  const canWrite = $derived(hasAnyPermission('inventory:forecast_write', 'inventory:update'));
  let alertsOpen = $state.raw(false);
  let sortKey = $state.raw<SortKey>('material');
  let sortDir = $state.raw<SortDir>('asc');
  let materialFilter = $state.raw('');
  let brandFilter = $state.raw('');
  let cartModal = $state.raw<SkuForecast | null>(null);
  let listOpen = $state.raw(false);
  let chartDays = $state.raw<ChartDays>(30);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
    enabled: canRead,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const skuSettingsListQuery = createQuery(() => ({
    queryKey: ['sku-settings'],
    queryFn: api.getSkuSettings,
    staleTime: 60_000,
    enabled: canRead,
  }));
  const { data: skuSettingsList = [] } = $derived(skuSettingsListQuery.current);
  const usageHistoryQuery = createQuery(() => ({
    queryKey: ['all-usage-history-forecast'],
    queryFn: () => api.getAllUsageHistory(5000),
    staleTime: 60_000,
    enabled: canRead,
  }));
  const { data: usageHistory = [] } = $derived(usageHistoryQuery.current);
  const shoppingListQuery = createQuery(() => ({
    queryKey: ['shopping-list'],
    queryFn: api.getShoppingList,
    staleTime: 30_000,
    enabled: canRead,
  }));
  const { data: shoppingList = [] } = $derived(shoppingListQuery.current);
  const globalLeadTime = $derived(settings?.forecast_global_lead_time_days ?? 0);
  const settingsMap = $derived.by(() => {
    const m = new Map<string, FilamentSkuSettings>();
    for (const s of skuSettingsList) m.set(skuKey(s.material, s.subtype, s.brand, s.color_name), s);
    return m;
  });
  const usageBySpoolId = $derived.by(() => {
    const m = new Map<number, SpoolUsageRecord[]>();
    for (const r of usageHistory) {
      const arr = m.get(r.spool_id) ?? [];
      arr.push(r);
      m.set(r.spool_id, arr);
    }
    return m;
  });
  const groups = $derived.by((): SkuGroup[] => {
    const map = new Map<string, SkuGroup>();
    for (const spool of spools) {
      if (spool.archived_at) continue;
      const key = skuKey(spool.material, spool.subtype, spool.brand, spool.color_name);
      const g = map.get(key) ?? {
        key,
        material: spool.material,
        subtype: spool.subtype,
        brand: spool.brand,
        colorName: spool.color_name,
        spools: [],
      };
      g.spools.push(spool);
      map.set(key, g);
    }
    return [...map.values()];
  });
  const forecasts = $derived.by((): SkuForecast[] => {
    const today = new Date();
    today.setHours(0, 0, 0, 0);

    return groups.map((group): SkuForecast => {
      // Fall back to the NULL-colour row that pre-upgrade users have so their
      // lead-time / safety-margin overrides survive the first load after the
      // color_name column is added (#forecast-color-grouping migration).
      const skuSettings =
        settingsMap.get(group.key) ??
        (group.colorName !== null
          ? (settingsMap.get(skuKey(group.material, group.subtype, group.brand, null)) ?? null)
          : null);
      const skuLeadTime = skuSettings?.lead_time_days ?? 0;
      const effectiveLeadTimeDays = Math.max(globalLeadTime, skuLeadTime);
      const marginValue = skuSettings?.safety_margin_value ?? 14;
      const marginUnit = skuSettings?.safety_margin_unit ?? 'days';

      const totalRemainingG = group.spools.reduce(
        (s, sp) => s + Math.max(0, sp.label_weight - sp.weight_used),
        0,
      );
      const totalLabelG = group.spools.reduce((s, sp) => s + sp.label_weight, 0);
      // Consumed since baseline (post-reset); see InventoryPage stats calc (#1390).
      const totalUsedG = group.spools.reduce(
        (s, sp) => s + Math.max(0, sp.weight_used - (sp.weight_used_baseline ?? 0)),
        0,
      );

      // Only include history from spools that haven't been reset — pre-reset
      // events on a reset spool have no anchor timestamp so they'd inflate the
      // rate. Spools without a baseline are clean and keep their records.
      const groupHistory: SpoolUsageRecord[] = [];
      for (const s of group.spools) {
        if ((s.weight_used_baseline ?? 0) === 0) {
          groupHistory.push(...(usageBySpoolId.get(s.id) ?? []));
        }
      }

      let dailyRateG: number | null = null;
      let dailyRateStdDev: number | null = null;
      let rateTier: SkuForecast['rateTier'] = 'none';

      const histResult = computeHistoryRate(groupHistory);
      if (histResult !== null) {
        dailyRateG = histResult.rate;
        dailyRateStdDev = histResult.stdDev;
        rateTier = 'history';
      } else {
        const delta = computeDeltaRate(group.spools);
        if (delta !== null) {
          dailyRateG = delta;
          rateTier = 'delta';
        }
      }

      const σ = dailyRateStdDev ?? (dailyRateG !== null ? dailyRateG * 0.2 : 0);
      const statisticalSafetyStockG = Z_95 * σ * Math.sqrt(effectiveLeadTimeDays);
      // safety margin: user-defined buffer on top of statistical safety stock
      const safetyMarginG =
        marginUnit === 'g' ? marginValue : dailyRateG !== null ? dailyRateG * marginValue : marginValue * 5;
      const safetyStockG = statisticalSafetyStockG + safetyMarginG;
      const reorderPointG = dailyRateG !== null ? dailyRateG * effectiveLeadTimeDays + safetyStockG : 0;

      const daysRemaining = dailyRateG && dailyRateG > 0 ? Math.floor(totalRemainingG / dailyRateG) : null;
      const projectedEmptyDate = daysRemaining !== null ? addDays(today, daysRemaining) : null;

      const daysUntilROP =
        dailyRateG && dailyRateG > 0 ? Math.floor((totalRemainingG - reorderPointG) / dailyRateG) : null;

      const reorderTriggerDate = daysUntilROP !== null ? addDays(today, Math.max(0, daysUntilROP)) : null;
      const stockBreakAlert =
        dailyRateG !== null && dailyRateG > 0 && effectiveLeadTimeDays > 0 &&
        totalRemainingG / dailyRateG <= effectiveLeadTimeDays;
      const reorderAlert = !stockBreakAlert && daysUntilROP !== null && daysUntilROP <= 0;

      return {
        group,
        settings: skuSettings,
        totalRemainingG,
        totalLabelG,
        totalSpools: group.spools.length,
        totalUsedG,
        dailyRateG,
        dailyRateStdDev,
        rateTier,
        effectiveLeadTimeDays,
        safetyStockG,
        reorderPointG,
        daysRemaining,
        daysUntilROP,
        projectedEmptyDate,
        reorderTriggerDate,
        reorderAlert,
        stockBreakAlert,
      };
    });
  });
  const uniqueMaterials = $derived.by(() => [...new Set(groups.map((g) => g.material))].sort());
  const uniqueBrands = $derived.by(
    () => [...new Set(groups.map((g) => g.brand).filter(Boolean))].sort() as string[],
  );
  const sortedForecasts = $derived.by(() => {
    let arr = [...forecasts];
    if (materialFilter) arr = arr.filter((f) => f.group.material === materialFilter);
    if (brandFilter) arr = arr.filter((f) => f.group.brand === brandFilter);
    arr.sort((a, b) => {
      let va: number | string = 0;
      let vb: number | string = 0;
      switch (sortKey) {
        case 'material':
          va = [a.group.material, a.group.subtype ?? '', a.group.brand ?? ''].join(' ').toLowerCase();
          vb = [b.group.material, b.group.subtype ?? '', b.group.brand ?? ''].join(' ').toLowerCase();
          break;
        case 'used':
          if (a.dailyRateG === null) return b.dailyRateG === null ? 0 : 1;
          if (b.dailyRateG === null) return -1;
          va = a.dailyRateG;
          vb = b.dailyRateG;
          break;
        case 'days_left':
          va = a.daysRemaining ?? 999999;
          vb = b.daysRemaining ?? 999999;
          break;
        case 'stock':
          va = a.totalRemainingG;
          vb = b.totalRemainingG;
          break;
      }
      const cmp = va < vb ? -1 : va > vb ? 1 : 0;
      return sortDir === 'asc' ? cmp : -cmp;
    });
    return arr;
  });
  const alerts = $derived.by(() =>
    forecasts.filter((f) => !f.settings?.alerts_snoozed && (f.stockBreakAlert || f.reorderAlert)),
  );
  const top5 = $derived.by(() =>
    [...forecasts]
      .filter((f) => f.dailyRateG !== null)
      .sort((a, b) => b.totalUsedG - a.totalUsedG)
      .slice(0, 5),
  );
  function handleSort(key: SortKey) {
    if (sortKey === key) sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    else {
      sortKey = key;
      sortDir = key === 'days_left' ? 'asc' : 'desc';
    }
  }
  const shoppingListBadge = $derived(shoppingList.length > 0 ? shoppingList.length : null);
  function setChartDays(value: typeof chartDays) {
    chartDays = value;
  }
</script>

{#if !canRead}<div class="flex flex-col items-center justify-center py-16 text-bambu-gray gap-3">
    <Lock class="w-8 h-8 opacity-40" />
    <p class="text-sm">{t('forecast.noReadAccess')}</p>
  </div>{:else}<div class="space-y-5">
    <div class="flex flex-wrap items-center gap-3">
      {#if alerts.length > 0}<button
          onclick={() => (alertsOpen = !alertsOpen)}
          class={`flex items-center gap-2 px-3 py-1.5 rounded-lg border text-sm font-medium transition-colors ${
            alerts.some((f) => f.stockBreakAlert)
              ? 'bg-red-100 dark:bg-red-500/15 border-red-300 dark:border-red-500/30 text-red-700 dark:text-red-300 hover:bg-red-200 dark:hover:bg-red-500/25'
              : 'bg-yellow-100 dark:bg-yellow-500/15 border-yellow-300 dark:border-yellow-500/30 text-yellow-700 dark:text-yellow-300 hover:bg-yellow-200 dark:hover:bg-yellow-500/25'
          }`}
        >
          <AlertTriangle class="w-4 h-4" />
          {t('forecast.alertCount', { count: alerts.length })}
          {#if alertsOpen}<ChevronUp class="w-3.5 h-3.5" />{:else}<ChevronDown class="w-3.5 h-3.5" />{/if}
        </button>{/if}

      {#if hasPermission('settings:update')}<GlobalLeadTimeSetting
          value={globalLeadTime}
          onSave={async (v) => {
            try {
              await api.updateSettings({ forecast_global_lead_time_days: v });
              void queryClient.invalidateQueries({ queryKey: ['settings'] });
              showToast(t('forecast.globalLeadTimeSaved'), 'success');
              return true;
            } catch {
              showToast(t('forecast.failedSaveSettings'), 'error');
              return false;
            }
          }}
        />{/if}

      <select
        value={materialFilter}
        onchange={(e) => (materialFilter = e.currentTarget.value)}
        class={`px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors cursor-pointer focus:outline-none ${
          materialFilter
            ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
            : 'bg-transparent text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
        }`}
      >
        <option value="">{t('inventory.material')}</option>
        {#each uniqueMaterials as m (m)}
          <option value={m}>{m}</option>
        {/each}
      </select>

      <select
        value={brandFilter}
        onchange={(e) => (brandFilter = e.currentTarget.value)}
        class={`px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors cursor-pointer focus:outline-none ${
          brandFilter
            ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
            : 'bg-transparent text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
        }`}
      >
        <option value="">{t('inventory.brand')}</option>
        {#each uniqueBrands as b (b)}
          <option value={b}>{b}</option>
        {/each}
      </select>

      <button
        onclick={() => (listOpen = !listOpen)}
        class="relative flex items-center gap-2 px-3 py-1.5 rounded-lg border border-bambu-dark-tertiary text-bambu-gray hover:bg-bambu-dark-tertiary text-sm transition-colors ml-auto"
      >
        <ShoppingCart class="w-4 h-4" />
        <span class="hidden sm:inline">{t('forecast.shoppingList')}</span>
        {#if shoppingListBadge}<span
            class="absolute -top-1.5 -right-1.5 w-4 h-4 rounded-full bg-bambu-green text-white text-[10px] font-bold flex items-center justify-center"
          >
            {shoppingListBadge}
          </span>{/if}
      </button>
    </div>

    {#if alertsOpen && alerts.length > 0}<div class="space-y-2">
        {#each alerts as f (f.group.key)}
          <AlertBanner forecast={f} onCart={canWrite ? () => (cartModal = f) : undefined} />
        {/each}
      </div>{/if}

    {#if listOpen}<ShoppingListPanel
        items={shoppingList}
        {forecasts}
        {globalLeadTime}
        {canWrite}
        onClose={() => (listOpen = false)}
        onRemove={(id) => {
          api
            .removeFromShoppingList(id)
            .then(() => queryClient.invalidateQueries({ queryKey: ['shopping-list'] }))
            .catch(() => showToast(t('forecast.failedSaveSettings'), 'error'));
        }}
        onClear={() => {
          api
            .clearShoppingList()
            .then(() => queryClient.invalidateQueries({ queryKey: ['shopping-list'] }))
            .catch(() => showToast(t('forecast.failedSaveSettings'), 'error'));
        }}
      />{/if}

    {#if top5.length > 0}<UsageChart forecasts={top5} days={chartDays} onDaysChange={setChartDays} />{/if}

    {#if forecasts.length === 0}<div class="flex flex-col items-center justify-center py-16 text-bambu-gray">
        <TrendingDown class="w-10 h-10 mb-3 opacity-40" />
        <p class="text-sm">{t('forecast.noSpools')}</p>
      </div>{:else}<div
        class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary"
      >
        <div class="overflow-x-auto">
          <table class="w-full">
            <thead>
              <tr class="border-b border-bambu-dark-tertiary bg-bambu-dark-tertiary/30">
                <th class="w-8 px-4 py-3"></th>
                <SortableTh col="material" active={sortKey} dir={sortDir} onSort={handleSort}>
                  {t('forecast.sku')}
                </SortableTh>
                <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide">
                  {t('locations.spools')}
                </th>
                <SortableTh col="stock" active={sortKey} dir={sortDir} onSort={handleSort}>
                  {t('forecast.stock')}
                </SortableTh>
                <SortableTh col="used" active={sortKey} dir={sortDir} onSort={handleSort}>
                  {t('forecast.dailyRate')}
                </SortableTh>
                <SortableTh col="days_left" active={sortKey} dir={sortDir} onSort={handleSort}>
                  {t('forecast.daysLeft')}
                </SortableTh>
                <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide">
                  {t('forecast.emptyBy')}
                </th>
                <th class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide">
                  {t('forecast.reorderBy')}
                </th>

                <th class="w-24 px-4 py-3"></th>
              </tr>
            </thead>
            <tbody class="divide-y divide-bambu-dark-tertiary">
              {#each sortedForecasts as f (f.group.key)}
                <ForecastRow
                  forecast={f}
                  {globalLeadTime}
                  {canWrite}
                  onSaved={() => queryClient.invalidateQueries({ queryKey: ['sku-settings'] })}
                  onCart={() => (cartModal = f)}
                  {showToast}
                />
              {/each}
            </tbody>
          </table>
        </div>

        <div
          class="flex flex-wrap items-center gap-4 px-4 py-3 text-xs text-bambu-gray border-t border-bambu-dark-tertiary bg-bambu-dark-tertiary/20"
        >
          <span class="flex items-center gap-1.5">
            <span class="w-2 h-2 rounded-full bg-bambu-green inline-block"></span>
            {t('forecast.trendLegend')}
          </span>
          <span class="flex items-center gap-1.5">
            <span class="w-2 h-2 rounded-full bg-blue-400 inline-block"></span>
            {t('forecast.estimatedLegend')}
          </span>
          <span class="flex items-center gap-1.5">
            <span class="w-2 h-2 rounded-full bg-bambu-gray/40 inline-block"></span>
            {t('forecast.noDataLegend')}
          </span>
        </div>
      </div>{/if}

    {#if cartModal && canWrite}<AddToCartModal
        forecast={cartModal}
        onClose={() => (cartModal = null)}
        onAdd={(item) => {
          return api
            .addToShoppingList(item)
            .then(() => {
              queryClient.invalidateQueries({ queryKey: ['shopping-list'] });
              showToast(t('forecast.addedToCart'), 'success');
              cartModal = null;
              listOpen = true;
            })
            .catch(() => showToast(t('forecast.failedAddItem'), 'error'));
        }}
      />{/if}
  </div>{/if}
