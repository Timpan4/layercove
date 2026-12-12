<script lang="ts">
  import {
    GripVertical,
    Minimize2,
    Maximize2,
    EyeOff,
    FileSpreadsheet,
    FileText,
    Loader2,
    Eye,
    RotateCcw,
    Calculator,
    Calendar,
    ChevronDown,
    Users,
    BarChart3,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t as translate } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { resource } from './operations/requests.svelte';
  import QuickStatsWidget from './operations/QuickStatsWidget.svelte';
  import SuccessRateWidget from './operations/SuccessRateWidget.svelte';
  import TimeAccuracyWidget from './operations/TimeAccuracyWidget.svelte';
  import PrintActivityWidget from './operations/PrintActivityWidget.svelte';
  import PrinterStatsWidget from './operations/PrinterStatsWidget.svelte';
  import FilamentTrendsWidget from './operations/FilamentTrendsWidget.svelte';
  import FailureAnalysisWidget from './operations/FailureAnalysisWidget.svelte';
  import RecordsWidget from './operations/RecordsWidget.svelte';
  import Button from '../Button.svelte';
  import { auth, hasPermission } from '../auth.svelte';
  import { getCurrencySymbol } from '../../utils/currency';
  import {
    consumedGramsByMaterial,
    inventoryData,
    totalConsumedGrams,
    inventoryQueryKeys,
  } from './inventory/inventoryData';
  import { createQuery } from './inventory/query.svelte';
  import { defaultLayout, loadLayout, saveLayout, widgets, type WidgetId } from './operations/layout';
  import { type SpoolFallback } from '../../utils/spoolFallback';
  const t = $derived($translate);

  type TimeframePreset =
    'today' | 'this-week' | 'this-month' | 'last-7' | 'last-30' | 'last-90' | 'this-year' | 'all-time' | 'custom';

  interface TimeframeState {
    preset: TimeframePreset;
    dateFrom: string | undefined; // YYYY-MM-DD
    dateTo: string | undefined; // YYYY-MM-DD
  }

  function computeDateRange(preset: TimeframePreset): { dateFrom?: string; dateTo?: string } {
    const now = new Date();
    const y = now.getUTCFullYear(),
      m = now.getUTCMonth(),
      d = now.getUTCDate();
    const fmt = (dt: Date) => dt.toISOString().split('T')[0];
    const todayStr = fmt(now);

    switch (preset) {
      case 'today':
        return { dateFrom: todayStr, dateTo: todayStr };
      case 'this-week': {
        const day = now.getUTCDay();
        const start = new Date(Date.UTC(y, m, d - (day === 0 ? 6 : day - 1)));
        return { dateFrom: fmt(start), dateTo: todayStr };
      }
      case 'this-month':
        return { dateFrom: fmt(new Date(Date.UTC(y, m, 1))), dateTo: todayStr };
      case 'last-7':
        return { dateFrom: fmt(new Date(Date.UTC(y, m, d - 6))), dateTo: todayStr };
      case 'last-30':
        return { dateFrom: fmt(new Date(Date.UTC(y, m, d - 29))), dateTo: todayStr };
      case 'last-90':
        return { dateFrom: fmt(new Date(Date.UTC(y, m, d - 89))), dateTo: todayStr };
      case 'this-year':
        return { dateFrom: fmt(new Date(Date.UTC(y, 0, 1))), dateTo: todayStr };
      case 'all-time':
        return { dateFrom: undefined, dateTo: undefined };
      case 'custom':
        return {};
    }
  }

  const TIMEFRAME_PRESETS: TimeframePreset[] = [
    'today',
    'this-week',
    'this-month',
    'last-7',
    'last-30',
    'last-90',
    'this-year',
    'all-time',
  ];

  let layout = $state(loadLayout());
  const hiddenCount = $derived(layout.hidden.length);
  const visible = $derived(layout.order.filter((id) => !layout.hidden.includes(id)));
  let showHidden = $state(false);
  let dragging = $state<WidgetId | null>(null);
  let target = $state<WidgetId | null>(null);
  $effect(() => saveLayout(layout));

  function finishMove() {
    if (dragging && target && dragging !== target) {
      const index = layout.order.indexOf(target);
      layout.order.splice(layout.order.indexOf(dragging), 1);
      layout.order.splice(index, 0, dragging);
    }
    dragging = target = null;
  }

  function moveWithKeys(event: KeyboardEvent, id: WidgetId) {
    if (event.key === 'Escape') {
      dragging = target = null;
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      if (dragging === id) finishMove();
      else dragging = target = id;
    } else if (dragging === id && target && event.key.startsWith('Arrow')) {
      event.preventDefault();
      const direction = ['ArrowLeft', 'ArrowUp'].includes(event.key) ? -1 : 1;
      target = visible[visible.indexOf(target) + direction] ?? target;
    }
  }

  let isExporting = $state(false);
  let showExportMenu = $state(false);

  let isRecalculating = $state(false);
  let selectedUserId = $state<number | null>(null);
  let showUserPicker = $state(false);
  const canFilterByUser = $derived(auth.authEnabled && hasPermission('stats:filter_by_user'));
  let timeframe = $state<TimeframeState>(
    (() => {
      try {
        const saved = localStorage.getItem('bambusy-stats-timeframe');
        if (saved) {
          const parsed: unknown = JSON.parse(saved);
          if (parsed && typeof parsed === 'object' && 'preset' in parsed) {
            const preset = [...TIMEFRAME_PRESETS, 'custom' as const].find((value) => value === parsed.preset);
            if (preset)
              return {
                preset,
                dateFrom:
                  'dateFrom' in parsed && typeof parsed.dateFrom === 'string' ? parsed.dateFrom : undefined,
                dateTo: 'dateTo' in parsed && typeof parsed.dateTo === 'string' ? parsed.dateTo : undefined,
              };
          }
        }
      } catch {
        /* ignore */
      }
      return { preset: 'all-time', dateFrom: undefined, dateTo: undefined };
    })(),
  );
  let showTimeframePicker = $state(false);
  $effect(() => {
    localStorage.setItem('bambusy-stats-timeframe', JSON.stringify(timeframe));
  });
  const effectiveDateRange = $derived.by(() => {
    if (timeframe.preset === 'custom') {
      return { dateFrom: timeframe.dateFrom, dateTo: timeframe.dateTo };
    }
    return computeDateRange(timeframe.preset);
  });

  const createdByIdParam = $derived(selectedUserId !== null ? selectedUserId : undefined);
  const statsRequest = resource(() =>
    api.getArchiveStats({
      dateFrom: effectiveDateRange.dateFrom,
      dateTo: effectiveDateRange.dateTo,
      createdById: createdByIdParam,
    }),
  );
  const stats = $derived(statsRequest.data);
  const isLoading = $derived(statsRequest.isLoading);
  const isStatsFetching = $derived(statsRequest.isFetching);
  const refetchStats = statsRequest.refresh;
  const printersRequest = resource(() => api.getPrinters());
  const printers = $derived(printersRequest.data);
  const archivesRequest = resource(() =>
    api.getArchivesSlim(effectiveDateRange.dateFrom, effectiveDateRange.dateTo, createdByIdParam),
  );
  const archives = $derived(archivesRequest.data);
  const isArchivesFetching = $derived(archivesRequest.isFetching);
  const refetchArchives = archivesRequest.refresh;
  const settingsRequest = resource(() => api.getSettings());
  const settings = $derived(settingsRequest.data);

  const spoolSettings = createQuery(() => ({
    queryKey: inventoryQueryKeys.settings,
    queryFn: api.getSpoolmanSettings,
    staleTime: 300_000,
  }));
  const source = $derived(
    spoolSettings.current.data?.spoolman_enabled === 'true' && spoolSettings.current.data.spoolman_url
      ? 'spoolman'
      : 'local',
  );
  const allTimeAllUsers = $derived(timeframe.preset === 'all-time' && selectedUserId === null);
  const spoolsQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.spools(source),
    queryFn: inventoryData(source).getSpools,
    enabled: !!spoolSettings.current.data && allTimeAllUsers,
  }));
  const spools = $derived(spoolsQuery.current.isSuccess ? spoolsQuery.current.data : undefined);

  const spoolFallback: SpoolFallback | undefined = $derived.by(() => {
    if (!allTimeAllUsers) return undefined;
    if (!spools) return { status: 'unavailable' };
    return {
      status: 'ready',
      grams: totalConsumedGrams(spools),
      gramsByMaterial: consumedGramsByMaterial(spools),
    };
  });
  const smartPlugsRequest = resource(() => api.getSmartPlugs());
  const smartPlugs = $derived(smartPlugsRequest.data);
  const showEnergy = $derived((smartPlugs?.length ?? 0) > 0);
  const usersRequest = resource(
    () => api.getUsers(),
    () => canFilterByUser,
  );
  const users = $derived(usersRequest.data);
  const selectedUserLabel = $derived.by(() => {
    if (selectedUserId === null) return t('stats.allUsers', 'All Users');
    if (selectedUserId === -1) return t('stats.noUser', 'No User (System)');
    return users?.find((u) => u.id === selectedUserId)?.username ?? '?';
  });
  const handleExport = async (format: 'csv' | 'xlsx') => {
    showExportMenu = false;
    isExporting = true;
    try {
      const { blob, filename } = await api.exportStats({
        format,
        dateFrom: effectiveDateRange.dateFrom,
        dateTo: effectiveDateRange.dateTo,
        allTime: !effectiveDateRange.dateFrom && !effectiveDateRange.dateTo,
        createdById: createdByIdParam,
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = filename;
      a.click();
      URL.revokeObjectURL(url);
      showToast(t('stats.exportDownloaded'));
    } catch {
      showToast(t('stats.exportFailed'), 'error');
    } finally {
      isExporting = false;
    }
  };
  const handleRecalculateCosts = async () => {
    isRecalculating = true;
    try {
      const result = await api.recalculateCosts();
      await Promise.all([refetchStats(), refetchArchives()]);
      showToast(t('stats.recalculatedCosts', { count: result.updated }));
    } catch {
      showToast(t('stats.recalculateFailed'), 'error');
    } finally {
      isRecalculating = false;
    }
  };
  const isRefetching = $derived((isStatsFetching || isArchivesFetching) && !isLoading);
  const currency = $derived(getCurrencySymbol(settings?.currency || 'USD'));
  const printerMap = $derived(new Map(printers?.map((p) => [String(p.id), p.name]) || []));
  const printDates = $derived.by(() => archives?.map((a) => a.created_at) || []);
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Escape') {
      showTimeframePicker = showUserPicker = showExportMenu = false;
    }
  }}
/>
<div class="p-4 md:p-8">
  <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 mb-6">
    <div>
      <div class="flex items-center gap-2">
        <h1 class="text-2xl font-bold text-white flex items-center gap-3">
          <BarChart3 class="w-7 h-7 text-bambu-green" />
          {t('stats.title')}
        </h1>
        {#if isRefetching}
          <Loader2 class="w-5 h-5 text-bambu-green animate-spin" />
        {/if}
      </div>
      <p class="text-bambu-gray mt-1">{t('stats.subtitle')}</p>
    </div>
    <div class="flex items-center gap-2 flex-wrap">
      {#if hiddenCount > 0}
        <Button
          variant="secondary"
          onclick={() => {
            showHidden = !showHidden;
          }}
        >
          <Eye class="w-4 h-4" />
          {t('stats.hiddenCount', { count: hiddenCount })}
        </Button>
      {/if}
      <Button
        variant="secondary"
        onclick={() => {
          layout = defaultLayout();
          showHidden = false;
          showToast(t('stats.layoutReset'));
        }}
        disabled={!hasPermission('settings:update')}
        title={!hasPermission('settings:update') ? t('stats.noPermissionResetLayout') : undefined}
      >
        <RotateCcw class="w-4 h-4" />
        {t('stats.resetLayout')}
      </Button>
      <Button
        variant="secondary"
        onclick={handleRecalculateCosts}
        disabled={isRecalculating || !hasPermission('archives:update_all')}
        title={!hasPermission('archives:update_all')
          ? t('stats.noPermissionRecalculate')
          : t('stats.recalculateCostsHint')}
      >
        {#if isRecalculating}
          <Loader2 class="w-4 h-4 animate-spin" />
        {:else}
          <Calculator class="w-4 h-4" />
        {/if}
        {t('stats.recalculateCosts')}
      </Button>
      <div class="relative">
        <Button variant="secondary" onclick={() => (showExportMenu = !showExportMenu)} disabled={isExporting}>
          {#if isExporting}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <FileSpreadsheet class="w-4 h-4" />
          {/if}
          {t('stats.exportStats')}
        </Button>
        {#if showExportMenu}
          <button
            class="fixed inset-0 z-10"
            aria-label={t('common.close')}
            tabindex="-1"
            onclick={() => (showExportMenu = false)}
          ></button>
          <div
            class="absolute right-0 top-full mt-1 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-20"
          >
            <button
              class="w-full px-4 py-2 text-left text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center gap-2 rounded-t-lg"
              onclick={() => handleExport('csv')}
            >
              <FileText class="w-4 h-4" />
              {t('stats.exportAsCsv')}
            </button>
            <button
              class="w-full px-4 py-2 text-left text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center gap-2 rounded-b-lg"
              onclick={() => handleExport('xlsx')}
            >
              <FileSpreadsheet class="w-4 h-4" />
              {t('stats.exportAsExcel')}
            </button>
          </div>
        {/if}
      </div>
      {#if canFilterByUser && users && users.length > 0}
        <div class="relative">
          <Button variant="secondary" onclick={() => (showUserPicker = !showUserPicker)}>
            <Users class="w-4 h-4" />
            {selectedUserLabel}
            <ChevronDown class="w-3 h-3" />
          </Button>
          {#if showUserPicker}
            <button
              class="fixed inset-0 z-10"
              aria-label={t('common.close')}
              tabindex="-1"
              onclick={() => (showUserPicker = false)}
            ></button>
            <div
              class="absolute right-0 top-full mt-1 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-20 p-2 max-h-64 overflow-y-auto"
            >
              <button
                class={`w-full px-3 py-2 text-left text-sm rounded-md transition-colors ${
                  selectedUserId === null ? 'bg-bambu-green text-white' : 'text-white hover:bg-bambu-dark-tertiary'
                }`}
                onclick={() => {
                  selectedUserId = null;
                  showUserPicker = false;
                }}
              >
                {t('stats.allUsers', 'All Users')}
              </button>
              <button
                class={`w-full px-3 py-2 text-left text-sm rounded-md transition-colors ${
                  selectedUserId === -1 ? 'bg-bambu-green text-white' : 'text-white hover:bg-bambu-dark-tertiary'
                }`}
                onclick={() => {
                  selectedUserId = -1;
                  showUserPicker = false;
                }}
              >
                {t('stats.noUser', 'No User (System)')}
              </button>
              <div class="border-t border-bambu-dark-tertiary my-1"></div>
              {#each users as u (u.id)}
                <button
                  class={`w-full px-3 py-2 text-left text-sm rounded-md transition-colors ${
                    selectedUserId === u.id
                      ? 'bg-bambu-green text-white'
                      : 'text-white hover:bg-bambu-dark-tertiary'
                  }`}
                  onclick={() => {
                    selectedUserId = u.id;
                    showUserPicker = false;
                  }}
                >
                  {u.username}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      <div class="relative w-full sm:w-auto">
        <Button variant="secondary" onclick={() => (showTimeframePicker = !showTimeframePicker)}>
          <Calendar class="w-4 h-4" />
          {t(`stats.timeframe.${timeframe.preset}`)}
          <ChevronDown class="w-3 h-3" />
        </Button>
        {#if showTimeframePicker}
          <button
            class="fixed inset-0 z-10"
            aria-label={t('common.close')}
            tabindex="-1"
            onclick={() => (showTimeframePicker = false)}
          ></button>
          <div
            class="absolute left-0 sm:left-auto sm:right-0 top-full mt-1 w-64 max-w-full sm:max-w-none bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-20 p-2"
          >
            {#each TIMEFRAME_PRESETS as preset (preset)}
              <button
                class={`w-full px-3 py-2 text-left text-sm rounded-md transition-colors ${
                  timeframe.preset === preset
                    ? 'bg-bambu-green text-white'
                    : 'text-white hover:bg-bambu-dark-tertiary'
                }`}
                onclick={() => {
                  timeframe = { preset, dateFrom: undefined, dateTo: undefined };
                  showTimeframePicker = false;
                }}
              >
                {t(`stats.timeframe.${preset}`)}
              </button>
            {/each}
            <div class="border-t border-bambu-dark-tertiary my-2"></div>
            <button
              class={`w-full px-3 py-2 text-left text-sm rounded-md transition-colors ${
                timeframe.preset === 'custom'
                  ? 'bg-bambu-green text-white'
                  : 'text-white hover:bg-bambu-dark-tertiary'
              }`}
              onclick={() => (timeframe = { ...timeframe, preset: 'custom' })}
            >
              {t('stats.timeframe.custom')}
            </button>
            {#if timeframe.preset === 'custom'}
              <div class="mt-2 px-1 pb-1 space-y-2">
                <div>
                  <label for="stats-date-from" class="text-xs text-bambu-gray block mb-1">
                    {t('stats.timeframe.from')}
                  </label>
                  <input
                    id="stats-date-from"
                    type="date"
                    value={timeframe.dateFrom || ''}
                    max={timeframe.dateTo || new Date().toISOString().split('T')[0]}
                    oninput={(e) => (timeframe = { ...timeframe, dateFrom: e.currentTarget.value || undefined })}
                    class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-sm text-white [color-scheme:dark]"
                  />
                </div>
                <div>
                  <label for="stats-date-to" class="text-xs text-bambu-gray block mb-1">
                    {t('stats.timeframe.to')}
                  </label>
                  <input
                    id="stats-date-to"
                    type="date"
                    value={timeframe.dateTo || ''}
                    min={timeframe.dateFrom}
                    max={new Date().toISOString().split('T')[0]}
                    oninput={(e) => (timeframe = { ...timeframe, dateTo: e.currentTarget.value || undefined })}
                    class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-sm text-white [color-scheme:dark]"
                  />
                </div>
                <Button variant="primary" onclick={() => (showTimeframePicker = false)} class="w-full">
                  {t('common.apply')}
                </Button>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
  {#if showHidden && hiddenCount > 0}
    <div class="p-4 mb-4 bg-bambu-dark rounded-xl border border-bambu-dark-tertiary">
      <div class="flex flex-wrap gap-2">
        {#each layout.hidden as id (id)}
          <Button
            size="sm"
            variant="secondary"
            onclick={() => (layout.hidden = layout.hidden.filter((item) => item !== id))}
          >
            <Eye class="w-3 h-3" />{t(widgets[id].key)}
          </Button>
        {/each}
      </div>
    </div>
  {/if}
  {#if statsRequest.error || archivesRequest.error}
    <div role="alert" class="my-4 flex gap-3 items-center text-bambu-gray">
      {t('common.errorLoading')}
      <Button
        variant="secondary"
        onclick={() => {
          void refetchStats();
          void refetchArchives();
        }}
      >
        {t('common.retry')}
      </Button>
    </div>
  {/if}
  {#if isLoading}
    <div class="text-center py-12 text-bambu-gray">{t('stats.loadingStats')}</div>
  {:else if stats}
    <div class="grid grid-cols-1 sm:grid-cols-4 gap-6">
      {#each visible as id (id)}
        {@const size = layout.sizes[id] ?? widgets[id].size}
        <div
          role="region"
          aria-label={t(widgets[id].key)}
          class={[
            'min-w-0 bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary overflow-hidden',
            size === 4 ? 'sm:col-span-4' : size === 2 && 'sm:col-span-2',
            target === id && 'ring-2 ring-bambu-green shadow-lg',
            dragging === id && 'opacity-60',
          ]}
          ondragover={(event) => {
            if (dragging) {
              event.preventDefault();
              target = id;
            }
          }}
          ondrop={(event) => {
            event.preventDefault();
            finishMove();
          }}
        >
          <div
            class="flex items-center justify-between px-4 py-3 border-b border-bambu-dark-tertiary bg-bambu-dark/30"
          >
            <div class="flex items-center gap-2">
              <button
                draggable="true"
                title="Drag to reorder"
                aria-pressed={dragging === id}
                ondragstart={(event) => {
                  event.dataTransfer?.setData('text/plain', id);
                  dragging = target = id;
                }}
                ondragend={() => {
                  dragging = target = null;
                }}
                onkeydown={(event) => moveWithKeys(event, id)}
                class="cursor-grab active:cursor-grabbing p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
              >
                <GripVertical class="w-6 h-6 md:w-4 md:h-4 text-bambu-gray" />
              </button>
              <h3 class="text-sm font-medium text-white">{t(widgets[id].key)}</h3>
            </div>
            <div class="flex items-center gap-1">
              <button
                onclick={() => (layout.sizes[id] = size === 1 ? 2 : size === 2 ? 4 : 1)}
                title={`Size: ${size === 1 ? '1/4' : size === 2 ? '1/2' : 'Full'} - Click to cycle`}
                class="p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
              >
                {#if size === 4}<Minimize2 class="w-4 h-4 text-bambu-gray hover:text-white" />
                {:else}<Maximize2 class="w-4 h-4 text-bambu-gray hover:text-white" />{/if}
              </button>
              <button
                onclick={() => layout.hidden.push(id)}
                title="Hide widget"
                class="p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
              >
                <EyeOff class="w-4 h-4 text-bambu-gray hover:text-white" />
              </button>
            </div>
          </div>
          <div class="p-4">
            {#if id === 'quick-stats'}
              <QuickStatsWidget {stats} {currency} {spoolFallback} {showEnergy} />
            {:else if id === 'success-rate'}
              <SuccessRateWidget {stats} {printerMap} {size} />
            {:else if id === 'time-accuracy'}
              <TimeAccuracyWidget {stats} {printerMap} {size} />
            {:else if id === 'failure-analysis'}
              <FailureAnalysisWidget {size} {...effectiveDateRange} createdById={createdByIdParam} />
            {:else if id === 'print-activity'}
              <PrintActivityWidget {size} {printDates} {...effectiveDateRange} />
            {:else if id === 'records'}
              <RecordsWidget archives={archives || []} {currency} />
            {:else if id === 'printer-stats'}
              <PrinterStatsWidget {stats} archives={archives || []} {printerMap} />
            {:else if id === 'filament-trends'}
              <FilamentTrendsWidget archives={archives || []} {currency} {...effectiveDateRange} {spoolFallback} />
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
