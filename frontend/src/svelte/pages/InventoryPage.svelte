<script lang="ts">
  import {
    Plus,
    Loader2,
    Trash2,
    Archive,
    RotateCcw,
    Edit2,
    Package,
    Search,
    ChevronLeft,
    ChevronRight,
    ChevronsLeft,
    ChevronsRight,
    TrendingDown,
    Layers,
    Printer,
    AlertTriangle,
    X,
    Clock,
    LayoutGrid,
    TableProperties,
    Columns,
    ArrowUp,
    ArrowDown,
    ArrowUpDown,
    Group,
    ChevronDown,
    TrendingUp,
    Lock,
    Eraser,
    MapPin,
    Upload,
    Download,
  } from '@lucide/svelte';
  import ForecastPanel from './inventory/ForecastPanel.svelte';
  import { api, ApiError, type InventorySpool, type SpoolCatalogEntry } from '../../api/client';
  import {
    aggregateInventoryGroup,
    failedBulkCount,
    groupInventorySpools,
    inventoryData,
    inventoryQueryKeys,
    invalidateInventory,
    totalConsumedGrams,
  } from './inventory/inventoryData';
  import Button from '../Button.svelte';
  import { buildFilamentBackground } from '../../components/filamentSwatchHelpers';
  import SpoolFormModal from './inventory/SpoolFormModal.svelte';
  import { type SpoolFormMode } from './inventory/SpoolFormModalTypes';
  import ConfirmModal from './inventory/ConfirmModal.svelte';
  import ColumnConfigModal from './inventory/ColumnConfigModal.svelte';
  import { type ColumnConfig } from './inventory/ColumnConfigModalTypes';
  import LabelTemplatePickerModal from './inventory/LabelTemplatePickerModal.svelte';
  import SpoolCsvImportModal from './inventory/SpoolCsvImportModal.svelte';
  import LocationsModal from './inventory/LocationsModal.svelte';
  import BulkEditSpoolsModal from './inventory/BulkEditSpoolsModal.svelte';
  import { resolveSpoolColorName } from './inventory/catalog';
  import { getCurrencySymbol } from '../../utils/currency';
  import { type DateFormat } from '../../utils/date';
  import { filterSpoolsByQuery } from '../../utils/inventorySearch';
  import PaginationBar from './inventory/PaginationBar.svelte';
  import SpoolCard from './inventory/SpoolCard.svelte';
  import SpoolTableRow from './inventory/SpoolTableRow.svelte';
  import SpoolTableGroup from './inventory/SpoolTableGroup.svelte';
  import EmptyFilterState from './inventory/EmptyFilterState.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import { auth, hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { styles } from './inventory/styles';
  import { untrack } from 'svelte';
  import { navigate, url } from '../router';
  import { t as translations } from '../i18n';
  import {
    type ArchiveFilter,
    type UsageFilter,
    type ViewMode,
    type SortState,
    type DisplayItem,
    dedupeAndSort,
    DEFAULT_COLUMNS,
    loadColumnConfig,
    saveColumnConfig,
    formatWeight,
    MATERIAL_COLORS,
    type LocationDisplay,
    columnHeaders,
    columnSortValues,
    loadSortState,
    saveSortState,
  } from './inventory/InventoryPageTypes';

  const t = $derived($translations);
  const sourceQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.settings,
    queryFn: api.getSpoolmanSettings,
    staleTime: 300000,
  }));
  const sourceReady = $derived(sourceQuery.current.data !== undefined && !sourceQuery.current.isError);
  const source = $derived(
    sourceQuery.current.data?.spoolman_enabled === 'true' && sourceQuery.current.data.spoolman_url
      ? 'spoolman'
      : 'local',
  );
  const spoolmanMode = $derived(source === 'spoolman');
  const inventory = $derived(inventoryData(source));
  const authLoading = $derived(auth.loading);
  const canViewForecast = $derived(!authLoading && hasPermission('inventory:forecast_read'));
  const searchParams = $derived($url.searchParams);
  function replaceSearch(change: (p: URLSearchParams) => URLSearchParams, options?: { replace: boolean }) {
    const next = new URL(location.href);
    next.search = change(next.searchParams).toString();
    navigate(next.pathname + next.search + next.hash, options?.replace);
  }
  let formModal = $state.raw<{ spool?: InventorySpool | null; mode: SpoolFormMode } | null>(null);

  let confirmAction = $state.raw<
    | { type: 'delete' | 'archive' | 'reset-consumed-counter'; spoolId: number }
    | { type: 'reset-all-consumed-counters' }
    | null
  >(null);
  // Label printing (#809). null = closed; otherwise the IDs to print labels for.
  let labelPickerSpoolIds = $state.raw<number[] | null>(null);
  // CSV import/export (#1576). Local inventory only — hidden in Spoolman mode.
  let csvImportOpen = $state.raw(false);
  let exportingCsv = $state.raw(false);
  let locationsModalOpen = $state.raw(false);
  // Filter state
  let archiveFilter = $state.raw<ArchiveFilter>('active');
  let usageFilter = $state.raw<UsageFilter>('all');
  let materialFilter = $state.raw('');
  let brandFilter = $state.raw('');
  let categoryFilter = $state.raw('');
  let spoolFilter = $state.raw('');
  let stockFilter = $state.raw<'all' | 'stock' | 'configured'>('all');
  let search = $state.raw('');
  let viewMode = $state.raw<ViewMode>('table');
  let sortState = $state.raw<SortState>(untrack(() => loadSortState()));
  let columnConfig = $state.raw<ColumnConfig[]>(untrack(() => loadColumnConfig()));
  let showColumnModal = $state.raw(false);
  let groupSimilar = $state.raw(
    (() => {
      try {
        return localStorage.getItem('bambuddy-inventory-group') === 'true';
      } catch {
        return false;
      }
    })(),
  );
  let expandedGroups = $state.raw<Set<string>>(new Set());
  // Bulk-selection state for batch actions on the spool list (#1795).
  // Cleared when the user switches filter/tab/page because cross-page selection
  // produces a confusing toolbar count vs. visible-row count delta.
  let selectedIds = $state.raw<Set<number>>(new Set());
  let bulkEditOpen = $state.raw(false);
  let bulkConfirmAction = $state.raw<'delete' | 'archive' | 'restore' | 'reset-consumed-counter' | null>(
    null,
  );
  const toggleSelected = (id: number) => {
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedIds = next;
  };
  const clearSelection = () => (selectedIds = new Set());
  // Clear selection on any filter/tab change so the toolbar count stays
  // honest vs. what the user is actually looking at.
  $effect(() => {
    void archiveFilter;
    void usageFilter;
    void materialFilter;
    void brandFilter;
    void categoryFilter;
    void spoolFilter;
    void stockFilter;
    void search;
    void storageLocationFilter;
    void pageIndex;
    void pageSize;
    void sortState;
    void groupSimilar;
    void viewMode;
    void source;
    selectedIds = new Set();
    bulkEditOpen = false;
    bulkConfirmAction = null;
  });
  $effect.pre(() => {
    void source;
    void sourceReady;
    formModal = null;
    confirmAction = null;
    labelPickerSpoolIds = null;
    csvImportOpen = false;
  });
  // Pagination state (pageSize persisted to localStorage)
  let pageIndex = $state.raw(0);
  let pageSize = $state.raw(
    (() => {
      try {
        const stored = localStorage.getItem('bambuddy-inventory-pageSize');
        if (stored) {
          const n = Number(stored);
          if ([15, 30, 50, 100, -1].includes(n)) return n;
        }
      } catch {
        /* ignore */
      }
      return 15;
    })(),
  );
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const dateFormat: DateFormat = $derived(settings?.date_format || 'system');
  const spoolsQueryKey = $derived(inventoryQueryKeys.spools(source));
  const refreshSpoolQueries = () => invalidateInventory(queryClient, source);
  const spoolsQuery = createQuery(() => ({
    queryKey: spoolsQueryKey,
    enabled: sourceReady,
    queryFn: inventory.getSpools,
    refetchInterval: 30000,
  }));
  const { data: spools, isLoading } = $derived(spoolsQuery.current);
  // CSV export (#1576) — downloads the active inventory as a CSV file.
  const handleExportCsv = async () => {
    exportingCsv = true;
    try {
      await api.exportSpoolsCsv();
    } catch (err) {
      showToast(
        err instanceof Error ? err.message : t('inventory.csv.exportError', 'Export failed'),
        'error',
      );
    } finally {
      exportingCsv = false;
    }
  };
  // Shown as the tooltip on both CSV buttons when they're disabled in Spoolman mode.
  const spoolmanCsvHint = $derived(
    spoolmanMode
      ? t('inventory.csv.spoolmanHint', "In Spoolman mode, use Spoolman's built-in CSV import/export.")
      : undefined,
  );
  const storageLocationsQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.locations,
    queryFn: api.getLocations,
  }));
  const { data: storageLocations = [] } = $derived(storageLocationsQuery.current);
  // Deep-link / filter: ?location_id=<id> or ?location_id=__none__
  const _rawLocationParam = $derived(searchParams.get('location_id'));
  const storageLocationFilter = $derived(
    _rawLocationParam === '__none__'
      ? '__none__'
      : _rawLocationParam && /^\d+$/.test(_rawLocationParam) && Number(_rawLocationParam) > 0
        ? _rawLocationParam
        : '',
  );
  // Deep-link: open edit modal for ?spool=<id>
  // Prefer the already-loaded spool list (no extra API call); fall back to a
  // targeted fetch for the rare case where the full list hasn't arrived yet.
  const _rawSpoolParam = $derived(searchParams.get('spool'));
  // Only accept strings of digits representing a positive integer — guards against
  // NaN (Number('abc')), 0, negatives, and floats like '1.5' that would produce
  // an invalid path parameter and trigger unnecessary 422 responses from the API.
  const deepLinkSpoolId = $derived(
    _rawSpoolParam && /^\d+$/.test(_rawSpoolParam) && Number(_rawSpoolParam) > 0
      ? Number(_rawSpoolParam)
      : null,
  );
  const deepLinkInList = $derived(spools?.find((s) => s.id === deepLinkSpoolId) ?? null);
  const clearDeepLinkParam = () => {
    replaceSearch(
      (prev) => {
        prev.delete('spool');
        return prev;
      },
      { replace: true },
    );
  };
  // Targeted fetch — only fires when mode is known and spool isn't in the list yet
  const deepLinkSpoolQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.spool(source, deepLinkSpoolId),
    queryFn: () => inventory.getSpool(deepLinkSpoolId!),
    enabled: sourceReady && deepLinkSpoolId !== null && deepLinkInList === null,
    staleTime: Infinity,
    retry: (failureCount, error) => failureCount < 2 && !(error instanceof ApiError && error.status === 404),
  }));
  const {
    data: deepLinkSpool,
    isError: deepLinkFetchFailed,
    error: deepLinkError,
  } = $derived(deepLinkSpoolQuery.current);
  $effect(() => {
    if (!sourceReady || !deepLinkSpoolId) return;
    // Keep the selected object before replacing the URL. The router updates
    // searchParams synchronously, including all derived spool lookups.
    const selected = deepLinkInList ?? deepLinkSpool;
    if (selected?.id === deepLinkSpoolId) {
      formModal = { spool: selected, mode: 'edit' };
      clearDeepLinkParam();
    } else if (deepLinkFetchFailed) {
      clearDeepLinkParam();
      const is404 = deepLinkError instanceof ApiError && deepLinkError.status === 404;
      showToast(t(is404 ? 'inventory.deepLinkSpoolNotFound' : 'inventory.deepLinkFetchFailed'), 'error');
    }
  });
  const assignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments'],
    queryFn: () => api.getAssignments(),
    refetchInterval: 30000,
  }));
  const { data: assignments } = $derived(assignmentsQuery.current);
  // Spoolman-mode slot assignments. spool.id IS the spoolman_spool_id, so this
  // feeds into the same assignmentMap that the LOCATION column reads.
  const spoolmanSlotAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments-all'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: spoolmanMode,
    refetchInterval: 30000,
    staleTime: 10000,
    retry: 1,
  }));
  const { data: spoolmanSlotAssignments = [], isError: spoolmanSlotAssignmentsError } = $derived(
    spoolmanSlotAssignmentsQuery.current,
  );
  // Surface a single toast when the slot-assignment endpoint goes down — the
  // LOCATION column would otherwise silently show "-" for every Spoolman spool.
  // useRef guard prevents repeated toasts during refetchInterval polls.
  let slotErrorToastShown = false;
  $effect(() => {
    if (spoolmanSlotAssignmentsError && !slotErrorToastShown) {
      slotErrorToastShown = true;
      showToast(t('inventory.spoolmanUnreachable'), 'error');
    } else if (!spoolmanSlotAssignmentsError) {
      slotErrorToastShown = false;
    }
  });
  const catalogEntriesQuery = createQuery(() => ({
    queryKey: ['spool-catalog'],
    queryFn: () => api.getSpoolCatalog(),
  }));
  const { data: catalogEntries } = $derived(catalogEntriesQuery.current);
  const deleteMutation = createMutation({
    mutationFn: (id: number) => inventory.delete(id),
    onSuccess: () => {
      refreshSpoolQueries();
      showToast(t('inventory.spoolDeleted'), 'success');
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 404) {
        showToast(t('inventory.deleteSpoolNotFound'), 'error');
      } else if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.deleteFailed'), 'error');
      }
    },
  });
  const archiveMutation = createMutation({
    mutationFn: (id: number) => inventory.archive(id),
    onSuccess: () => {
      refreshSpoolQueries();
      showToast(t('inventory.spoolArchived'), 'success');
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 404) {
        showToast(t('inventory.archiveSpoolNotFound'), 'error');
      } else if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.archiveFailed'), 'error');
      }
    },
  });
  const restoreMutation = createMutation({
    mutationFn: (id: number) => inventory.restore(id),
    onSuccess: () => {
      refreshSpoolQueries();
      showToast(t('inventory.spoolRestored'), 'success');
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 404) {
        showToast(t('inventory.restoreSpoolNotFound'), 'error');
      } else if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.restoreFailed'), 'error');
      }
    },
  });
  const resetConsumedCounterMutation = createMutation({
    mutationFn: (id: number) => inventory.resetConsumed(id),
    onSuccess: () => {
      invalidateInventory(queryClient, source, false);
      showToast(t('inventory.consumedCounterReset'), 'success');
    },
    onError: () => {
      showToast(t('inventory.resetConsumedCounterFailed'), 'error');
    },
  });
  const bulkResetConsumedCounterMutation = createMutation({
    mutationFn: (ids: number[]) => inventory.bulkResetConsumed(ids),
    onSuccess: (data) => {
      invalidateInventory(queryClient, source, false);
      showToast(t('inventory.allConsumedCountersReset', { count: data.reset }), 'success');
      // Close any open bulk-confirm modal + clear selection so the toolbar
      // collapses after the action — matches the other three bulk mutations
      // and stops the confirm dialog from lingering after Reset.
      bulkConfirmAction = null;
      clearSelection();
    },
    onError: () => {
      showToast(t('inventory.resetConsumedCounterFailed'), 'error');
    },
  });
  // Bulk action mutations (#1795). Each invalidates the same query keys as
  // the per-spool equivalents so the table refreshes with the new state.
  const bulkUpdateMutation = createMutation({
    mutationFn: async ({
      ids,
      update,
    }: {
      ids: number[];
      update: Partial<
        Omit<InventorySpool, 'id' | 'archived_at' | 'created_at' | 'updated_at' | 'k_profiles'>
      >;
    }): Promise<{
      updated: number;
      not_found?: number[];
      errors?: Array<{ id: number; status: number; detail: string }>;
    }> => {
      return inventory.bulkUpdate(ids, update);
    },
    onSuccess: (data) => {
      refreshSpoolQueries();
      const failed = failedBulkCount(data);
      if (data.updated === 0) {
        showToast(t('inventory.bulk.updateAllFailed', { count: failed }), 'error');
        return; // keep modal open + selection intact so user can retry
      }
      if (failed > 0) {
        showToast(t('inventory.bulk.updatePartial', { ok: data.updated, failed }), 'warning');
      } else {
        showToast(t('inventory.bulk.updateSuccess', { count: data.updated }), 'success');
      }
      bulkEditOpen = false;
      clearSelection();
    },
    onError: (err: Error) => {
      showToast(err.message || t('inventory.bulk.updateFailed'), 'error');
    },
  });
  const bulkDeleteMutation = createMutation({
    mutationFn: async (
      ids: number[],
    ): Promise<{
      deleted: number;
      not_found?: number[];
      errors?: Array<{ id: number; status: number; detail: string }>;
    }> => {
      return inventory.bulkDelete(ids);
    },
    onSuccess: (data) => {
      refreshSpoolQueries();
      const failed = failedBulkCount(data);
      if (data.deleted === 0) {
        showToast(t('inventory.bulk.deleteAllFailed', { count: failed }), 'error');
        return;
      }
      if (failed > 0) {
        showToast(t('inventory.bulk.deletePartial', { ok: data.deleted, failed }), 'warning');
      } else {
        showToast(t('inventory.bulk.deleteSuccess', { count: data.deleted }), 'success');
      }
      bulkConfirmAction = null;
      clearSelection();
    },
    onError: (err: Error) => {
      showToast(err.message || t('inventory.bulk.deleteFailed'), 'error');
    },
  });
  const bulkArchiveMutation = createMutation({
    mutationFn: async (
      ids: number[],
    ): Promise<{
      archived: number;
      already_archived?: number[];
      not_found?: number[];
      errors?: Array<{ id: number; status: number; detail: string }>;
    }> => {
      return inventory.bulkArchive(ids);
    },
    onSuccess: (data) => {
      refreshSpoolQueries();
      // already-archived rows are NOT failures — they're correctly idempotent.
      const failed = failedBulkCount(data);
      if (data.archived === 0 && failed > 0) {
        showToast(t('inventory.bulk.archiveAllFailed', { count: failed }), 'error');
        return;
      }
      if (failed > 0) {
        showToast(t('inventory.bulk.archivePartial', { ok: data.archived, failed }), 'warning');
      } else {
        showToast(t('inventory.bulk.archiveSuccess', { count: data.archived }), 'success');
      }
      bulkConfirmAction = null;
      clearSelection();
    },
    onError: (err: Error) => {
      showToast(err.message || t('inventory.bulk.archiveFailed'), 'error');
    },
  });
  const bulkRestoreMutation = createMutation({
    mutationFn: async (
      ids: number[],
    ): Promise<{
      restored: number;
      already_active?: number[];
      not_found?: number[];
      errors?: Array<{ id: number; status: number; detail: string }>;
    }> => {
      return inventory.bulkRestore(ids);
    },
    onSuccess: (data) => {
      refreshSpoolQueries();
      const failed = failedBulkCount(data);
      if (data.restored === 0 && failed > 0) {
        showToast(t('inventory.bulk.restoreAllFailed', { count: failed }), 'error');
        return;
      }
      if (failed > 0) {
        showToast(t('inventory.bulk.restorePartial', { ok: data.restored, failed }), 'warning');
      } else {
        showToast(t('inventory.bulk.restoreSuccess', { count: data.restored }), 'success');
      }
      bulkConfirmAction = null;
      clearSelection();
    },
    onError: (err: Error) => {
      showToast(err.message || t('inventory.bulk.restoreFailed'), 'error');
    },
  });
  // Spool IDs the "Reset all usage" button bulk-targets. Includes archived
  // spools too — without them, the broadened "Total Consumed" stat (which
  // sums archived consumption per the #1390 follow-up) would stay non-zero
  // after a Reset-all click, surprising the user. Backend reset endpoints
  // (both internal and Spoolman) already accept archived IDs without a
  // route-level guard, so this just removes the frontend filter.
  const resetableSpoolIds = $derived.by(() => (spools ?? []).map((s) => s.id));
  const handleSyncWeight = async (spool: InventorySpool) => {
    if (spool.last_scale_weight == null) return;
    try {
      await inventory.syncWeight(spool.id, spool.last_scale_weight);
      invalidateInventory(queryClient, source, false);
      const spoolName = [spool.brand, spool.material, spool.color_name].filter(Boolean).join(' ');
      showToast(`Synced "${spoolName}" to scale weight`, 'success');
    } catch (e) {
      const is404 = e instanceof ApiError && e.status === 404;
      const is503 = e instanceof ApiError && e.status === 503;
      if (is404) showToast(t('inventory.syncWeightSpoolNotFound'), 'error');
      else if (is503) showToast(t('inventory.syncWeightSpoolmanUnreachable'), 'error');
      else showToast(t('inventory.syncWeightFailed'), 'error');
    }
  };
  // Low stock threshold from backend settings
  const lowStockThreshold = $derived(settings?.low_stock_threshold ?? 20);
  let showThresholdInput = $state.raw(false);
  let thresholdInput = $state.raw(untrack(() => lowStockThreshold.toString()));
  // Sync thresholdInput when lowStockThreshold changes and input is not shown
  $effect(() => {
    if (!showThresholdInput) {
      thresholdInput = lowStockThreshold.toString();
    }
  });
  const updateThresholdMutation = createMutation({
    mutationFn: (threshold: number) => api.updateSettings({ low_stock_threshold: threshold }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      showToast(t('common.saved'), 'success');
      showThresholdInput = false;
    },
    onError: () => {
      showToast(t('inventory.lowStockThresholdError'), 'error');
    },
  });
  // Stats calculation.
  //
  // "Total Consumed" sums over ALL spools (active AND archived) because it's
  // a running counter — past consumption of a now-archived spool is real
  // history and silently dropping it on archive made the running total
  // collapse mysteriously (#1390 follow-up). The other aggregates
  // (totalWeight, lowStock, byMaterial, activeCount) describe what's
  // currently in active inventory and stay active-only.
  const stats = $derived.by(() => {
    if (!spools) return null;
    const totalConsumed = totalConsumedGrams(spools);
    let totalWeight = 0;
    let lowStock = 0;
    let activeCount = 0;
    const byMaterial: Record<string, { count: number; weight: number }> = {};
    for (const s of spools) {
      if (s.archived_at) continue;
      activeCount++;
      const remaining = Math.max(0, s.label_weight - s.weight_used);
      totalWeight += remaining;
      const pct = s.label_weight > 0 ? (remaining / s.label_weight) * 100 : 0;
      const threshold = s.low_stock_threshold_pct ?? lowStockThreshold;
      if (pct < threshold) lowStock++;
      const mat = s.material || 'Unknown';
      if (!byMaterial[mat]) byMaterial[mat] = { count: 0, weight: 0 };
      byMaterial[mat].count++;
      byMaterial[mat].weight += remaining;
    }
    return { totalWeight, totalConsumed, lowStock, byMaterial, totalSpools: activeCount };
  });
  const inPrinterCount = $derived(
    (assignments?.length ?? 0) + (spoolmanMode ? spoolmanSlotAssignments.length : 0),
  );
  const currencySymbol = $derived(getCurrencySymbol(settings?.currency || 'USD'));
  // Map spool_id -> location display data for the LOCATION column.
  // Local SpoolAssignment entries first, then Spoolman SlotAssignment fills in
  // remaining IDs. Local wins on collision (defensive — modes are exclusive in
  // practice, but a stray pair with the same numeric id would otherwise be
  // unpredictable). spool.id IS the spoolman_spool_id in Spoolman mode.
  const assignmentMap = $derived.by<Record<number, LocationDisplay>>(() => {
    const map: Record<number, LocationDisplay> = {};
    for (const a of assignments || []) {
      map[a.spool_id] = {
        printer_id: a.printer_id,
        printer_name: a.printer_name,
        ams_id: a.ams_id,
        tray_id: a.tray_id,
        ams_label: a.ams_label ?? null,
      };
    }
    for (const a of spoolmanSlotAssignments) {
      // Defensive: skip malformed entries (missing or invalid spool id, ams id,
      // tray id). The server should already
      // reject these, but MITM proxies and stale CDN responses can drop fields.
      if (
        typeof a?.spoolman_spool_id !== 'number' ||
        a.spoolman_spool_id <= 0 ||
        typeof a.printer_id !== 'number' ||
        typeof a.ams_id !== 'number' ||
        typeof a.tray_id !== 'number'
      )
        continue;
      if (!map[a.spoolman_spool_id]) {
        map[a.spoolman_spool_id] = {
          printer_id: a.printer_id,
          printer_name: a.printer_name ?? null,
          ams_id: a.ams_id,
          tray_id: a.tray_id,
          ams_label: a.ams_label ?? null,
        };
      }
    }
    return map;
  });
  // Map catalog_id -> catalog entry for spool name column
  const catalogMap = $derived.by(() => {
    const map: Record<number, SpoolCatalogEntry> = {};
    for (const e of catalogEntries || []) {
      map[e.id] = e;
    }
    return map;
  });
  // Top materials by weight for stat card pills
  const topMaterials = $derived.by(() => {
    if (!stats) return [];
    return Object.entries(stats.byMaterial)
      .sort((a, b) => b[1].weight - a[1].weight)
      .slice(0, 4);
  });
  // Filtering pipeline
  const filteredSpools = $derived.by(() => {
    let filtered = spools || [];

    // Archive filter
    if (archiveFilter === 'active') {
      filtered = filtered.filter((s) => !s.archived_at);
    } else {
      filtered = filtered.filter((s) => !!s.archived_at);
    }

    // Usage filter
    if (usageFilter === 'used') {
      filtered = filtered.filter((s) => s.weight_used > 0);
    } else if (usageFilter === 'new') {
      filtered = filtered.filter((s) => s.weight_used === 0);
    } else if (usageFilter === 'lowstock') {
      filtered = filtered.filter((s) => {
        const remaining = Math.max(0, s.label_weight - s.weight_used);
        const pct = s.label_weight > 0 ? (remaining / s.label_weight) * 100 : 0;
        const threshold = s.low_stock_threshold_pct ?? lowStockThreshold;
        return pct < threshold;
      });
    }

    // Material dropdown
    if (materialFilter) {
      filtered = filtered.filter((s) => s.material === materialFilter);
    }

    // Brand dropdown
    if (brandFilter) {
      filtered = filtered.filter((s) => s.brand === brandFilter);
    }

    // Category dropdown (#729)
    if (categoryFilter) {
      if (categoryFilter === '__none__') {
        filtered = filtered.filter((s) => !s.category);
      } else {
        filtered = filtered.filter((s) => s.category === categoryFilter);
      }
    }

    // Spool name dropdown
    if (spoolFilter) {
      const catalogId = Number(spoolFilter);
      filtered = filtered.filter((s) => s.core_weight_catalog_id === catalogId);
    }

    // Storage location dropdown (#1400). `__none__` lets the user find
    // spools that haven't been assigned a storage location yet.
    if (storageLocationFilter) {
      if (storageLocationFilter === '__none__') {
        filtered = filtered.filter((s) => !s.location_id && !s.storage_location?.trim());
      } else {
        const locId = Number(storageLocationFilter);
        const locName = storageLocations
          .find((l) => l.id === locId)
          ?.name?.trim()
          .toLowerCase();
        filtered = filtered.filter((s) => {
          if (s.location_id != null) return s.location_id === locId;
          if (locName) return (s.storage_location || '').trim().toLowerCase() === locName;
          return false;
        });
      }
    }

    // Stock filter
    if (stockFilter === 'stock') {
      filtered = filtered.filter((s) => !s.slicer_filament);
    } else if (stockFilter === 'configured') {
      filtered = filtered.filter((s) => !!s.slicer_filament);
    }

    // Global search
    if (search) {
      filtered = filterSpoolsByQuery(filtered, search);
    }

    return filtered;
  });
  // Reset page on filter changes
  const resetPage = () => (pageIndex = 0);
  const setStorageLocationFilter = (value: string) => {
    replaceSearch(
      (prev) => {
        prev.delete('location_id');
        if (value) {
          prev.set('location_id', value);
        }
        return prev;
      },
      { replace: true },
    );
    resetPage();
  };
  // Unique values for filter dropdowns
  const uniqueMaterials = $derived([...new Set(spools?.map((s) => s.material) || [])].sort());
  const uniqueBrands = $derived(
    [...new Set(spools?.map((s) => s.brand).filter(Boolean) || [])].sort() as string[],
  );
  const uniqueCategories = $derived(
    [...new Set((spools?.map((s) => s.category?.trim()).filter(Boolean) as string[]) || [])].sort(),
  );
  const hasUncategorized = $derived((spools ?? []).some((s) => !s.category));
  const uniqueSpoolCatalogIds = $derived(
    [
      ...new Set(spools?.map((s) => s.core_weight_catalog_id).filter((id): id is number => id != null) || []),
    ].sort((a, b) => {
      const nameA = (catalogMap[a]?.name || '').toLowerCase();
      const nameB = (catalogMap[b]?.name || '').toLowerCase();
      return nameA.localeCompare(nameB);
    }),
  );
  // #1400: storage-location distinct values. `.trim()` so accidental
  // trailing whitespace doesn't show up as a separate option.
  const hasUnsetStorageLocation = $derived(
    (spools ?? []).some((s) => !s.location_id && !s.storage_location?.trim()),
  );
  // Check if any filters are non-default
  const hasActiveFilters = $derived(
    archiveFilter !== 'active' ||
      usageFilter !== 'all' ||
      !!materialFilter ||
      !!brandFilter ||
      !!categoryFilter ||
      !!spoolFilter ||
      !!storageLocationFilter ||
      stockFilter !== 'all' ||
      !!search,
  );
  const handleColumnConfigSave = (config: ColumnConfig[]) => {
    columnConfig = config;
    saveColumnConfig(config);
  };
  // Visible column IDs in order
  const visibleColumns = $derived.by(() => columnConfig.filter((c) => c.visible).map((c) => c.id));
  const handleSort = (colId: string) => {
    if (!columnSortValues[colId]) return; // Not sortable

    let next: SortState;
    if (sortState?.column === colId) {
      // Toggle direction, or clear on third click
      next = sortState.direction === 'asc' ? { column: colId, direction: 'desc' } : null;
    } else {
      next = { column: colId, direction: 'asc' };
    }
    saveSortState(next);
    sortState = next;
    resetPage();
  };
  // Sort filtered spools
  const sortedSpools = $derived.by(() => {
    if (!sortState) return filteredSpools;
    const extractor = columnSortValues[sortState.column];
    if (!extractor) return filteredSpools;
    const sorted = [...filteredSpools].sort((a, b) => {
      const va = extractor(a, assignmentMap);
      const vb = extractor(b, assignmentMap);
      if (va < vb) return sortState?.direction === 'asc' ? -1 : 1;
      if (va > vb) return sortState?.direction === 'asc' ? 1 : -1;
      return 0;
    });
    return sorted;
  });
  // Group similar spools when toggle is active
  const displayItems = $derived.by((): DisplayItem[] => {
    if (!groupSimilar) return sortedSpools.map((spool) => ({ type: 'single', spool }));
    return groupInventorySpools(sortedSpools, assignmentMap);
  });
  // Pagination (after sorting) — pageSize -1 means "All"
  const showAll = $derived(pageSize === -1);
  const totalDisplayItems = $derived(displayItems.length);
  const effectivePageSize = $derived(showAll ? totalDisplayItems || 1 : pageSize);
  const totalPages = $derived(Math.max(1, Math.ceil(totalDisplayItems / effectivePageSize)));
  const safePageIndex = $derived(showAll ? 0 : Math.min(pageIndex, totalPages - 1));
  const pagedItems = $derived(
    showAll
      ? displayItems
      : displayItems.slice(safePageIndex * effectivePageSize, (safePageIndex + 1) * effectivePageSize),
  );
  $effect(() => {
    if (spools === undefined) return;
    if (pageIndex !== safePageIndex) pageIndex = safePageIndex;
    if (!selectedIds.size) return;
    const visible = new Set(pagedItems.flatMap((item) =>
      item.type === 'group' ? item.spools.map((s) => s.id) : [item.spool.id]));
    if ([...selectedIds].some((id) => !visible.has(id))) {
      selectedIds = new Set([...selectedIds].filter((id) => visible.has(id)));
      bulkConfirmAction = null;
      bulkEditOpen = false;
    }
  });
  const toggleGroupSimilar = () => {
    const next = !groupSimilar;
    groupSimilar = next;
    expandedGroups = new Set();
    resetPage();
    try {
      localStorage.setItem('bambuddy-inventory-group', String(next));
    } catch {
      /* ignore */
    }
  };
  const toggleGroupExpand = (key: string) => {
    const next = new Set(expandedGroups);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    expandedGroups = next;
  };
  const handlePageSizeChange = (size: number) => {
    pageSize = size;
    pageIndex = 0;
    try {
      localStorage.setItem('bambuddy-inventory-pageSize', String(size));
    } catch {
      /* ignore */
    }
  };
  const clearAllFilters = () => {
    archiveFilter = 'active';
    usageFilter = 'all';
    materialFilter = '';
    brandFilter = '';
    categoryFilter = '';
    spoolFilter = '';
    stockFilter = 'all';
    search = '';
    replaceSearch(
      (prev) => {
        prev.delete('location_id');
        return prev;
      },
      { replace: true },
    );
    resetPage();
  };
  function setPageIndex(value: typeof pageIndex) {
    pageIndex = value;
  }
</script>

{#if sourceQuery.current.isError}
  <div role="alert" class="p-4">
    {sourceQuery.current.error.message}
    <Button onclick={() => void sourceQuery.current.refetch()}>{t('common.retry')}</Button>
  </div>
{:else if !sourceReady}
  <p role="status" class="p-4">{t('common.loading')}</p>
{:else}
<div class="p-4 md:p-8 space-y-6">
  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
    <div>
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <Package class="w-7 h-7 text-bambu-green" />
        {t('inventory.title')}
      </h1>
      <p class="text-bambu-gray mt-1">{t('inventory.subtitle')}</p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <Button
        variant="secondary"
        disabled={spoolmanMode}
        onclick={() => (csvImportOpen = true)}
        title={spoolmanCsvHint}
      >
        <Upload class="w-4 h-4" />
        {t('inventory.csv.importButton', 'Import CSV')}
      </Button>
      <Button
        variant="secondary"
        disabled={spoolmanMode || exportingCsv}
        onclick={handleExportCsv}
        title={spoolmanCsvHint}
      >
        {#if exportingCsv}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Download class="w-4 h-4" />{/if}
        {t('inventory.csv.exportButton', 'Export CSV')}
      </Button>
      <Button variant="secondary" onclick={() => (locationsModalOpen = true)}>
        <MapPin class="w-4 h-4" />
        {t('locations.manage')}
      </Button>
      <Button
        variant="secondary"
        disabled={filteredSpools.length === 0}
        onclick={() => (labelPickerSpoolIds = filteredSpools.map((s) => s.id))}
        title={filteredSpools.length === 0
          ? t('inventory.labels.noSpoolsTitle', 'No spools to label')
          : t(
              'inventory.labels.bulkTitle',
              'Pick spools to print labels for from the {{count}} currently shown',
              { count: filteredSpools.length },
            )}
      >
        <Printer class="w-4 h-4" />
        {t('inventory.labels.printLabels', 'Print labels…')}
      </Button>
      <Button onclick={() => (formModal = { spool: null, mode: 'create' })}>
        <Plus class="w-4 h-4" />
        {t('inventory.addSpool')}
      </Button>
    </div>
  </div>

  {#if stats && !isLoading}<div class="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-5 gap-3">
      <div class="bg-bambu-dark-secondary rounded-lg p-4">
        <div class="flex items-center gap-2 mb-1">
          <Package class="w-4 h-4 text-bambu-green" />
          <span class="text-xs text-bambu-gray font-medium uppercase tracking-wide"
            >{t('inventory.totalInventory')}</span
          >
        </div>
        <div class="text-xl font-bold text-white">{formatWeight(stats.totalWeight, true)}</div>
        <div class="text-xs text-bambu-gray mt-1">
          {stats.totalSpools}
          {stats.totalSpools !== 1 ? t('inventory.spools') : t('inventory.spool')}
        </div>
      </div>

      <div class="bg-bambu-dark-secondary rounded-lg p-4">
        <div class="flex items-center justify-between gap-2 mb-1">
          <div class="flex items-center gap-2">
            <TrendingDown class="w-4 h-4 text-blue-600 dark:text-blue-400" />
            <span class="text-xs text-bambu-gray font-medium uppercase tracking-wide"
              >{t('inventory.totalConsumed')}</span
            >
          </div>
          {#if stats.totalConsumed > 0 && resetableSpoolIds.length > 0}<button
              onclick={() => (confirmAction = { type: 'reset-all-consumed-counters' })}
              class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 rounded transition-colors"
              title={t('inventory.resetAllConsumedCountersTooltip')}
              aria-label={t('inventory.resetAllConsumedCounters')}
            >
              <Eraser class="w-3.5 h-3.5" />
            </button>{/if}
        </div>
        <div class="text-xl font-bold text-white">{formatWeight(stats.totalConsumed, true)}</div>
        <div class="text-xs text-bambu-gray mt-1">{t('inventory.sinceTracking')}</div>
      </div>

      <div class="bg-bambu-dark-secondary rounded-lg p-4">
        <div class="flex items-center gap-2 mb-1">
          <Layers class="w-4 h-4 text-green-600 dark:text-green-400" />
          <span class="text-xs text-bambu-gray font-medium uppercase tracking-wide"
            >{t('inventory.byMaterial')}</span
          >
        </div>
        <div class="flex flex-wrap gap-1.5 mt-1">
          {#each topMaterials as [mat, data] (mat)}
            <span
              class={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs font-medium ${MATERIAL_COLORS[mat] || 'bg-bambu-dark-tertiary text-bambu-gray'}`}
            >
              {mat} <span class="opacity-70">{formatWeight(data.weight, true)}</span>
            </span>
          {/each}
        </div>
      </div>

      <div class="bg-bambu-dark-secondary rounded-lg p-4">
        <div class="flex items-center gap-2 mb-1">
          <Printer class="w-4 h-4 text-purple-600 dark:text-purple-400" />
          <span class="text-xs text-bambu-gray font-medium uppercase tracking-wide"
            >{t('inventory.inPrinter')}</span
          >
        </div>
        <div class="text-xl font-bold text-white">{inPrinterCount}</div>
        <div class="text-xs text-bambu-gray mt-1">{t('inventory.loadedInAms')}</div>
      </div>

      <div class="bg-bambu-dark-secondary rounded-lg p-4">
        <div class="flex items-center gap-2 mb-1">
          <AlertTriangle class="w-4 h-4 text-yellow-600 dark:text-yellow-400" />
          <span class="text-xs text-bambu-gray font-medium uppercase tracking-wide"
            >{t('inventory.lowStock')}</span
          >
        </div>
        <div
          class={`text-xl font-bold ${stats.lowStock > 0 ? 'text-yellow-700 dark:text-yellow-400' : 'text-white'}`}
        >
          {stats.lowStock}
        </div>
        <div class="text-xs text-bambu-gray mt-1 flex items-center gap-2">
          {#if showThresholdInput}<form
              onsubmit={(e) => {
                e.preventDefault();
                const val = parseFloat(thresholdInput);
                if (!isNaN(val) && val >= 0.1 && val <= 99.9) {
                  updateThresholdMutation.mutate(val);
                } else {
                  showToast(t('inventory.lowStockThresholdError'), 'error');
                }
              }}
              class="flex items-center gap-2"
            >
              <span class="text-xs text-bambu-gray">{'<'}</span>
              <input
                type="text"
                inputmode="decimal"
                pattern={String.raw`^\d{0,2}(\.\d?)?$`}
                maxlength={4}
                value={thresholdInput}
                oninput={(e) => {
                  // Only allow up to 2 digits before decimal and 1 after
                  const val = e.currentTarget.value.replace(/[^\d.]/g, '');
                  if (/^\d{0,2}(\.\d?)?$/.test(val)) {
                    thresholdInput = val;
                  }
                }}
                class="px-1.5 py-1 rounded border border-bambu-dark-tertiary text-xs text-white bg-bambu-dark-secondary focus:outline-none focus:border-bambu-green w-14 text-center"
                onwheel={(e) => e.currentTarget.blur()}
                disabled={updateThresholdMutation.isPending}
              />
              <span class="text-xs text-bambu-gray">%</span>
              <Button type="submit" size="sm" disabled={updateThresholdMutation.isPending}
                >{t('common.save')}</Button
              >
              <Button
                type="button"
                size="sm"
                variant="ghost"
                onclick={() => (showThresholdInput = false)}
                disabled={updateThresholdMutation.isPending}>{t('common.cancel')}</Button
              >
            </form>{:else}
            <span class="text-bambu-gray">{'< '}{lowStockThreshold}%</span>
            <button
              class="p-1.5 text-bambu-gray hover:text-white rounded transition-colors"
              title={t('common.edit')}
              onclick={() => {
                thresholdInput = lowStockThreshold.toString();
                showThresholdInput = true;
              }}
            >
              <Edit2 class="w-4 h-4" />
            </button>
          {/if}
        </div>
      </div>
    </div>{/if}

  <div class="flex flex-col sm:flex-row gap-3 items-start sm:items-center justify-between">
    <div class={`relative flex-1 max-w-md ${viewMode === 'forecast' ? 'invisible pointer-events-none' : ''}`}>
      <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50" />
      <input
        type="text"
        value={search}
        oninput={(e) => {
          search = e.currentTarget.value;
          resetPage();
        }}
        placeholder={t('inventory.search')}
        class="w-full pl-10 pr-8 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
      />
      {#if search}<button
          onclick={() => {
            search = '';
            resetPage();
          }}
          class="absolute right-3 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
        >
          <X class="w-4 h-4" />
        </button>{/if}
    </div>
    <div class="flex items-center gap-2">
      {#if viewMode === 'table'}<button
          onclick={() => (showColumnModal = true)}
          class="flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium text-bambu-gray border border-bambu-dark-tertiary rounded-lg hover:bg-bambu-dark-tertiary transition-colors"
          title={t('inventory.configureColumns')}
        >
          <Columns class="w-4 h-4" />
          <span class="hidden sm:inline">{t('inventory.columns')}</span>
        </button>{/if}

      {#if viewMode !== 'forecast'}<button
          onclick={toggleGroupSimilar}
          class={`flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium border rounded-lg transition-colors ${
            groupSimilar
              ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
              : 'text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
          }`}
          title={t('inventory.groupSimilar')}
        >
          <Group class="w-4 h-4" />
          <span class="hidden sm:inline">{t('inventory.groupSimilar')}</span>
        </button>{/if}

      <div class="flex bg-bambu-dark-primary border border-bambu-dark-tertiary rounded-lg overflow-hidden">
        <button
          onclick={() => (viewMode = 'table')}
          aria-label={t('inventory.table')}
          aria-pressed={viewMode === 'table'}
          class={`flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium transition-colors ${
            viewMode === 'table'
              ? 'bg-bambu-green text-white'
              : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
          }`}
        >
          <TableProperties class="w-4 h-4" />
          <span class="hidden sm:inline">{t('inventory.table')}</span>
        </button>
        <button
          onclick={() => (viewMode = 'cards')}
          aria-label={t('inventory.cards')}
          aria-pressed={viewMode === 'cards'}
          class={`flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium transition-colors ${
            viewMode === 'cards'
              ? 'bg-bambu-green text-white'
              : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
          }`}
        >
          <LayoutGrid class="w-4 h-4" />
          <span class="hidden sm:inline">{t('inventory.cards')}</span>
        </button>
        <button
          onclick={() => canViewForecast && (viewMode = 'forecast')}
          aria-label={t('forecast.title')}
          aria-pressed={viewMode === 'forecast'}
          disabled={!canViewForecast}
          title={canViewForecast ? undefined : t('forecast.noReadAccess')}
          class={`flex items-center gap-1.5 px-3 py-1.5 text-sm font-medium transition-colors disabled:opacity-40 disabled:cursor-not-allowed ${
            viewMode === 'forecast'
              ? 'bg-bambu-green text-white'
              : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
          }`}
        >
          {#if canViewForecast}<TrendingUp class="w-4 h-4" />{:else}<Lock class="w-4 h-4" />{/if}
          <span class="hidden sm:inline">{t('forecast.title')}</span>
        </button>
      </div>
    </div>
  </div>

  <div class={`flex flex-wrap items-center gap-2 ${viewMode === 'forecast' ? 'hidden' : ''}`}>
    <div class="flex items-center rounded-lg border border-bambu-dark-tertiary overflow-hidden">
      <button
        onclick={() => {
          archiveFilter = 'active';
          resetPage();
        }}
        class={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium transition-colors ${
          archiveFilter === 'active'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        <Package class="w-3.5 h-3.5" />
        {t('inventory.active')}
      </button>
      <button
        onclick={() => {
          archiveFilter = 'archived';
          resetPage();
        }}
        class={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium transition-colors ${
          archiveFilter === 'archived'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        <Archive class="w-3.5 h-3.5" />
        {t('inventory.archived')}
      </button>
    </div>
    <div class="w-px h-5 bg-bambu-dark-tertiary"></div>

    <div class="flex items-center rounded-lg border border-bambu-dark-tertiary overflow-hidden">
      <button
        onclick={() => {
          usageFilter = 'all';
          resetPage();
        }}
        class={`px-3 py-1.5 text-xs font-medium transition-colors ${
          usageFilter === 'all'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        {t('inventory.all')}
      </button>
      <button
        onclick={() => {
          usageFilter = 'used';
          resetPage();
        }}
        class={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium transition-colors ${
          usageFilter === 'used'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        <Clock class="w-3.5 h-3.5" />
        {t('inventory.used')}
      </button>
      <button
        onclick={() => {
          usageFilter = 'new';
          resetPage();
        }}
        class={`px-3 py-1.5 text-xs font-medium transition-colors ${
          usageFilter === 'new'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        {t('inventory.new')}
      </button>
      <button
        onclick={() => {
          usageFilter = 'lowstock';
          resetPage();
        }}
        class={`flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium transition-colors ${
          usageFilter === 'lowstock'
            ? 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        <AlertTriangle class="w-3.5 h-3.5" />
        {t('inventory.lowStock')}
      </button>
    </div>

    <div class="flex items-center rounded-lg border border-bambu-dark-tertiary overflow-hidden">
      <button
        onclick={() => {
          stockFilter = 'all';
          resetPage();
        }}
        class={`px-3 py-1.5 text-xs font-medium transition-colors ${
          stockFilter === 'all'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        {t('inventory.all')}
      </button>
      <button
        onclick={() => {
          stockFilter = 'stock';
          resetPage();
        }}
        class={`px-3 py-1.5 text-xs font-medium transition-colors ${
          stockFilter === 'stock'
            ? 'bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        {t('inventory.stock')}
      </button>
      <button
        onclick={() => {
          stockFilter = 'configured';
          resetPage();
        }}
        class={`px-3 py-1.5 text-xs font-medium transition-colors ${
          stockFilter === 'configured'
            ? 'bg-bambu-green/20 text-bambu-green'
            : 'text-bambu-gray hover:bg-bambu-dark-tertiary'
        }`}
      >
        {t('inventory.configured')}
      </button>
    </div>
    <div class="w-px h-5 bg-bambu-dark-tertiary"></div>

    <select
      aria-label={t('inventory.material')}
      value={materialFilter}
      onchange={(e) => {
        materialFilter = e.currentTarget.value;
        resetPage();
      }}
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
      aria-label={t('inventory.brand')}
      value={brandFilter}
      onchange={(e) => {
        brandFilter = e.currentTarget.value;
        resetPage();
      }}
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

    {#if uniqueCategories.length > 0 || categoryFilter}<select
        aria-label={t('inventory.category')}
        value={categoryFilter}
        onchange={(e) => {
          categoryFilter = e.currentTarget.value;
          resetPage();
        }}
        class={`px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors cursor-pointer focus:outline-none ${
          categoryFilter
            ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
            : 'bg-transparent text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
        }`}
      >
        <option value="">{t('inventory.category')}</option>
        {#each uniqueCategories as c (c)}
          <option value={c}>{c}</option>
        {/each}
        {#if hasUncategorized}<option value="__none__">{t('inventory.categoryNone')}</option>{/if}
      </select>{/if}

    {#if uniqueSpoolCatalogIds.length > 0}<select
        aria-label={t('inventory.spoolName')}
        value={spoolFilter}
        onchange={(e) => {
          spoolFilter = e.currentTarget.value;
          resetPage();
        }}
        class={`px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors cursor-pointer focus:outline-none ${
          spoolFilter
            ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
            : 'bg-transparent text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
        }`}
      >
        <option value="">{t('inventory.spoolName')}</option>
        {#each uniqueSpoolCatalogIds as id (id)}
          <option value={String(id)}>{catalogMap[id]?.name || `#${id}`}</option>
        {/each}
      </select>{/if}

    {#if storageLocations.length > 0 || storageLocationFilter}<select
        aria-label={t('inventory.storageLocation')}
        value={storageLocationFilter}
        onchange={(e) => {
          setStorageLocationFilter(e.currentTarget.value);
        }}
        class={`px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors cursor-pointer focus:outline-none ${
          storageLocationFilter
            ? 'bg-bambu-green/20 text-bambu-green border-bambu-green/30'
            : 'bg-transparent text-bambu-gray border-bambu-dark-tertiary hover:bg-bambu-dark-tertiary'
        }`}
      >
        <option value="">{t('inventory.storageLocation')}</option>
        {#each storageLocations as loc (loc.id)}
          <option value={String(loc.id)}>{loc.name}</option>
        {/each}
        {#if hasUnsetStorageLocation}<option value="__none__">{t('inventory.storageLocationNone')}</option
          >{/if}
      </select>{/if}

    {#if hasActiveFilters}
      <div class="w-px h-5 bg-bambu-dark-tertiary"></div>
      <button
        onclick={clearAllFilters}
        class="flex items-center gap-1 text-xs text-bambu-gray hover:text-bambu-green transition-colors"
      >
        <X class="w-3.5 h-3.5" />
        {t('inventory.clearFilters')}
      </button>
    {/if}

    {#if viewMode !== 'forecast'}<span class="ml-auto text-xs text-bambu-gray">
        {sortedSpools.length}
        {sortedSpools.length !== 1 ? t('inventory.spools') : t('inventory.spool')}
        {#if groupSimilar && totalDisplayItems < sortedSpools.length}{` (${totalDisplayItems} ${t('inventory.groupedRows')})`}{/if}
      </span>{/if}
  </div>

  {#if selectedIds.size > 0 && viewMode !== 'forecast'}<div
      class="sticky top-2 z-10 mb-4 flex items-center gap-2 px-3 py-2 bg-bambu-green/10 border border-bambu-green/30 rounded-lg backdrop-blur-sm"
    >
      <span class="text-sm text-bambu-green font-medium">
        {t('inventory.bulk.selectionCount', { count: selectedIds.size })}
      </span>
      <div class="ml-auto flex flex-wrap items-center gap-2">
        <Button size="sm" variant="secondary" onclick={() => (bulkEditOpen = true)}>
          <Edit2 class="w-3.5 h-3.5 mr-1.5" />
          {t('inventory.bulk.edit')}
        </Button>
        <Button size="sm" variant="secondary" onclick={() => (labelPickerSpoolIds = [...selectedIds])}>
          <Printer class="w-3.5 h-3.5 mr-1.5" />
          {t('inventory.bulk.printLabels')}
        </Button>
        <Button size="sm" variant="secondary" onclick={() => (bulkConfirmAction = 'reset-consumed-counter')}>
          <Eraser class="w-3.5 h-3.5 mr-1.5" />
          {t('inventory.bulk.resetUsage')}
        </Button>
        {#if archiveFilter === 'archived'}<Button
            size="sm"
            variant="secondary"
            onclick={() => (bulkConfirmAction = 'restore')}
          >
            <RotateCcw class="w-3.5 h-3.5 mr-1.5" />
            {t('inventory.bulk.restore')}
          </Button>{:else}<Button
            size="sm"
            variant="secondary"
            onclick={() => (bulkConfirmAction = 'archive')}
          >
            <Archive class="w-3.5 h-3.5 mr-1.5" />
            {t('inventory.bulk.archive')}
          </Button>{/if}
        <Button size="sm" variant="danger" onclick={() => (bulkConfirmAction = 'delete')}>
          <Trash2 class="w-3.5 h-3.5 mr-1.5" />
          {t('inventory.bulk.delete')}
        </Button>
        <button
          class="p-1.5 text-bambu-gray hover:text-white rounded transition-colors"
          onclick={clearSelection}
          title={t('inventory.bulk.clearSelection')}
          aria-label={t('inventory.bulk.clearSelection')}
        >
          <X class="w-4 h-4" />
        </button>
      </div>
    </div>{/if}

  {#if isLoading}<div class="flex justify-center py-16">
      <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
    </div>{:else if viewMode === 'forecast'}<ForecastPanel
      spools={spools || []}
    />{:else if viewMode === 'cards'}{#if pagedItems.length > 0}
      <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-4">
        {#each pagedItems as item}
          {#if item.type === 'group'}{@const { key, spools: groupSpools, representative: rep } = item}
            {@const groupRemaining = groupSpools.reduce(
              (sum, s) => sum + Math.max(0, s.label_weight - s.weight_used),
              0,
            )}
            {@const groupBannerStyle = buildFilamentBackground({
              rgba: rep.rgba,
              extraColors: rep.extra_colors,
              effectType: rep.effect_type,
              subtype: rep.subtype,
              effectSize: 'groupheader',
            })}
            {@const isExpanded = expandedGroups.has(key)}
            <div class="col-span-full">
              <div
                role="button"
                tabindex={0}
                aria-expanded={isExpanded}
                onkeydown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    toggleGroupExpand(key);
                  }
                }}
                class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-green/30 hover:border-bambu-green transition-colors cursor-pointer"
                onclick={() => toggleGroupExpand(key)}
              >
                <div class="h-10 flex items-center px-4 gap-3" use:styles={groupBannerStyle}>
                  <span class="bg-white/90 text-gray-800 px-3 py-0.5 rounded-full text-sm font-medium">
                    {resolveSpoolColorName(rep.color_name, rep.rgba) || '-'}
                  </span>
                </div>
                <div class="px-4 py-3 flex items-center justify-between">
                  <div class="flex items-center gap-3">
                    <ChevronDown
                      class={`w-4 h-4 text-bambu-gray transition-transform ${isExpanded ? '' : '-rotate-90'}`}
                    />
                    <div>
                      <h3 class="font-semibold text-white">
                        {rep.material}{rep.subtype ? ` ${rep.subtype}` : ''}
                      </h3>
                      <p class="text-sm text-bambu-gray">{rep.brand || '-'}</p>
                    </div>
                  </div>
                  <div class="flex items-center gap-2">
                    <span class="text-sm text-bambu-gray" title={t('inventory.remaining')}>
                      {formatWeight(groupRemaining)}
                    </span>
                    <span
                      class="text-xs font-medium bg-bambu-green/20 text-bambu-green px-2 py-0.5 rounded-full"
                    >
                      {t('inventory.groupedSpools', { count: groupSpools.length })}
                    </span>
                  </div>
                </div>
              </div>

              {#if isExpanded}<div
                  class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-4 mt-2 ml-4"
                >
                  {#each groupSpools as spool}
                    {@const remaining = Math.max(0, spool.label_weight - spool.weight_used)}
                    {@const pct = spool.label_weight > 0 ? (remaining / spool.label_weight) * 100 : 0}
                    <SpoolCard
                      {spool}
                      {remaining}
                      {pct}
                      onClick={() => (formModal = { spool, mode: 'edit' })}
                      onPrintLabel={() => (labelPickerSpoolIds = [spool.id])}
                      onCopy={() => (formModal = { spool: spool, mode: 'copy' })}
                      {t}
                    />
                  {/each}
                </div>{/if}
            </div>{:else}{@const spool = item.spool}
            {@const remaining = Math.max(0, spool.label_weight - spool.weight_used)}
            {@const pct = spool.label_weight > 0 ? (remaining / spool.label_weight) * 100 : 0}
            <SpoolCard
              {spool}
              {remaining}
              {pct}
              onClick={() => (formModal = { spool, mode: 'edit' })}
              onPrintLabel={() => (labelPickerSpoolIds = [spool.id])}
              onCopy={() => (formModal = { spool: spool, mode: 'copy' })}
              {t}
            />{/if}
        {/each}
      </div>

      <PaginationBar
        pageIndex={safePageIndex}
        {pageSize}
        totalRows={totalDisplayItems}
        {totalPages}
        onPageChange={setPageIndex}
        onPageSizeChange={handlePageSizeChange}
        {t}
      />
    {:else}<EmptyFilterState
        hasFilters={hasActiveFilters}
        onAddSpool={() => (formModal = { spool: null, mode: 'create' })}
        {t}
      />{/if}{:else if pagedItems.length > 0}<div
      class="bg-bambu-dark-secondary rounded-lg overflow-hidden border border-bambu-dark-tertiary"
    >
      <div class="overflow-x-auto">
        <table class="w-full">
          <thead>
            <tr class="border-b border-bambu-dark-tertiary bg-bambu-dark-tertiary/30">
              <th class="w-10 px-3 py-3">
                <input
                  type="checkbox"
                  class="h-4 w-4 cursor-pointer"
                  aria-label={t('inventory.bulk.selectAllVisible')}
                  checked={pagedItems.length > 0 &&
                    pagedItems.every((item) => {
                      const ids = item.type === 'group' ? item.spools.map((s) => s.id) : [item.spool.id];
                      return ids.every((id) => selectedIds.has(id));
                    })}
                  onchange={(e) => {
                    if (e.currentTarget.checked) {
                      const next = new Set(selectedIds);
                      for (const item of pagedItems) {
                        const ids = item.type === 'group' ? item.spools.map((s) => s.id) : [item.spool.id];
                        for (const id of ids) next.add(id);
                      }
                      selectedIds = next;
                    } else {
                      const next = new Set(selectedIds);
                      for (const item of pagedItems) {
                        const ids = item.type === 'group' ? item.spools.map((s) => s.id) : [item.spool.id];
                        for (const id of ids) next.delete(id);
                      }
                      selectedIds = next;
                    }
                  }}
                />
              </th>
              {#each visibleColumns as colId}
                {@const sortable = !!columnSortValues[colId]}
                {@const isActive = sortState?.column === colId}
                <th
                  class={`text-left ${sortable ? 'p-0' : 'py-3 px-4'} text-xs font-medium uppercase tracking-wide select-none ${colId === 'remaining' ? 'min-w-[150px]' : ''} ${
                    sortable ? 'cursor-pointer hover:text-bambu-green transition-colors' : ''
                  } ${isActive ? 'text-bambu-green' : 'text-bambu-gray'}`}
                  aria-sort={sortable
                    ? isActive
                      ? sortState?.direction === 'asc'
                        ? 'ascending'
                        : 'descending'
                      : 'none'
                    : undefined}
                >
                  {#if sortable}<button
                      type="button"
                      onclick={() => handleSort(colId)}
                      class="flex w-full items-center gap-1 py-3 px-4 text-left uppercase tracking-wide rounded focus-visible:outline focus-visible:outline-2 focus-visible:outline-bambu-green"
                    >
                      {columnHeaders[colId]?.(t) ?? colId}
                      {#if isActive}{#if sortState?.direction === 'asc'}<ArrowUp
                            class="w-3 h-3"
                          />{:else}<ArrowDown class="w-3 h-3" />{/if}{:else}<ArrowUpDown
                          class="w-3 h-3 opacity-30"
                        />{/if}
                    </button>{:else}<span>{columnHeaders[colId]?.(t) ?? colId}</span>{/if}
                </th>
              {/each}
              <th class="text-right py-3 px-4 text-xs font-medium text-bambu-gray uppercase tracking-wide"
                >{t('common.actions')}</th
              >
            </tr>
          </thead>
          <tbody>
            {#each pagedItems as item}
              {#if item.type === 'group'}{@const { key, spools: groupSpools } = item}
                {@const isExpanded = expandedGroups.has(key)}
                {@const headerSpool = aggregateInventoryGroup(groupSpools)}
                {@const remaining = Math.max(0, headerSpool.label_weight - headerSpool.weight_used)}
                {@const pct = headerSpool.label_weight > 0 ? (remaining / headerSpool.label_weight) * 100 : 0}
                <SpoolTableGroup
                  spools={groupSpools}
                  {headerSpool}
                  {remaining}
                  {pct}
                  {isExpanded}
                  onToggle={() => toggleGroupExpand(key)}
                  {selectedIds}
                  onToggleSelected={toggleSelected}
                  onToggleGroupSelected={(ids, select) => {
                    const next = new Set(selectedIds);
                    for (const id of ids) {
                      if (select) next.add(id);
                      else next.delete(id);
                    }
                    selectedIds = next;
                  }}
                  onEdit={(s) => (formModal = { spool: s, mode: 'edit' })}
                  onCopy={(s) => (formModal = { spool: s, mode: 'copy' })}
                  onRestore={(id) => restoreMutation.mutate(id)}
                  onArchive={(id) => (confirmAction = { type: 'archive', spoolId: id })}
                  onDelete={(id) => (confirmAction = { type: 'delete', spoolId: id })}
                  onPrintLabel={(id) => (labelPickerSpoolIds = [id])}
                  onResetConsumedCounter={(id) =>
                    (confirmAction = { type: 'reset-consumed-counter', spoolId: id })}
                  {visibleColumns}
                  {assignmentMap}
                  {catalogMap}
                  {currencySymbol}
                  {dateFormat}
                  {t}
                  onSyncWeight={handleSyncWeight}
                />{:else}{@const spool = item.spool}
                {@const remaining = Math.max(0, spool.label_weight - spool.weight_used)}
                {@const pct = spool.label_weight > 0 ? (remaining / spool.label_weight) * 100 : 0}
                <SpoolTableRow
                  {spool}
                  {remaining}
                  {pct}
                  isSelected={selectedIds.has(spool.id)}
                  onToggleSelected={() => toggleSelected(spool.id)}
                  onEdit={() => (formModal = { spool, mode: 'edit' })}
                  onCopy={() => (formModal = { spool: spool, mode: 'copy' })}
                  onRestore={() => restoreMutation.mutate(spool.id)}
                  onArchive={() => (confirmAction = { type: 'archive', spoolId: spool.id })}
                  onDelete={() => (confirmAction = { type: 'delete', spoolId: spool.id })}
                  onPrintLabel={() => (labelPickerSpoolIds = [spool.id])}
                  onResetConsumedCounter={() =>
                    (confirmAction = { type: 'reset-consumed-counter', spoolId: spool.id })}
                  {visibleColumns}
                  {assignmentMap}
                  {catalogMap}
                  {currencySymbol}
                  {dateFormat}
                  {t}
                  onSyncWeight={handleSyncWeight}
                />{/if}
            {/each}
          </tbody>
        </table>
      </div>

      <div
        class="flex items-center justify-between px-4 py-3 bg-bambu-dark-tertiary/50 border-t border-bambu-dark-tertiary text-sm"
      >
        <span class="text-bambu-gray">
          {#if showAll}{`${totalDisplayItems} ${totalDisplayItems !== 1 ? t('inventory.spools') : t('inventory.spool')}`}{:else}{t(
              'inventory.showing',
            )}
            {safePageIndex * effectivePageSize + 1}
            {t('inventory.to')}{' '}
            {Math.min((safePageIndex + 1) * effectivePageSize, totalDisplayItems)}{' '}
            {t('inventory.of')}
            {totalDisplayItems}
            {totalDisplayItems !== 1 ? t('inventory.spools') : t('inventory.spool')}{/if}
        </span>
        <div class="flex items-center gap-2">
          <span class="text-bambu-gray">{t('inventory.show')}</span>
          <select
            aria-label={t('inventory.show')}
            value={pageSize}
            onchange={(e) => handlePageSizeChange(Number(e.currentTarget.value))}
            class="px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:border-bambu-green"
          >
            {#each [15, 30, 50, 100] as n (n)}
              <option value={n}>{n}</option>
            {/each}
            <option value={-1}>{t('inventory.all')}</option>
          </select>
          {#if !showAll}
            <button
              onclick={() => (pageIndex = 0)}
              disabled={safePageIndex === 0}
              class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
              aria-label={t('common.firstPage')}
            >
              <ChevronsLeft class="w-4 h-4" />
            </button>
            <button
              aria-label={t('common.previous')}
              onclick={() => (pageIndex = Math.max(0, safePageIndex - 1))}
              disabled={safePageIndex === 0}
              class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
            >
              <ChevronLeft class="w-4 h-4" />
            </button>
            <span class="text-bambu-gray px-2 whitespace-nowrap">
              {t('inventory.page')}
              {safePageIndex + 1}
              {t('inventory.of')}
              {totalPages}
            </span>
            <button
              aria-label={t('common.next')}
              onclick={() => (pageIndex = Math.min(totalPages - 1, safePageIndex + 1))}
              disabled={safePageIndex >= totalPages - 1}
              class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
            >
              <ChevronRight class="w-4 h-4" />
            </button>
            <button
              onclick={() => (pageIndex = totalPages - 1)}
              disabled={safePageIndex >= totalPages - 1}
              class="p-1.5 rounded text-bambu-gray hover:text-white disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
              aria-label={t('common.lastPage')}
            >
              <ChevronsRight class="w-4 h-4" />
            </button>
          {/if}
        </div>
      </div>
    </div>{:else}<EmptyFilterState
      hasFilters={hasActiveFilters}
      onAddSpool={() => (formModal = { spool: null, mode: 'create' })}
      {t}
    />{/if}

  {#if formModal !== null}<SpoolFormModal
      isOpen={true}
      onClose={() => (formModal = null)}
      spool={formModal.spool}
      mode={formModal.mode}
      {currencySymbol}
      {source}
    />{/if}

  {#if confirmAction}<ConfirmModal
      title={confirmAction.type === 'delete'
        ? t('common.delete')
        : confirmAction.type === 'archive'
          ? t('inventory.archive')
          : confirmAction.type === 'reset-consumed-counter'
            ? t('inventory.resetConsumedCounter')
            : t('inventory.resetAllConsumedCounters')}
      message={confirmAction.type === 'delete'
        ? t('inventory.deleteConfirm')
        : confirmAction.type === 'archive'
          ? t('inventory.archiveConfirm')
          : confirmAction.type === 'reset-consumed-counter'
            ? t('inventory.resetConsumedCounterConfirm')
            : t('inventory.resetAllConsumedCountersConfirm', { count: resetableSpoolIds.length })}
      confirmText={confirmAction.type === 'delete'
        ? t('common.delete')
        : confirmAction.type === 'archive'
          ? t('inventory.archive')
          : t('inventory.resetConsumedCounter')}
      variant={confirmAction.type === 'archive' ? 'warning' : 'danger'}
      onConfirm={() => {
        if (!confirmAction) return;
        if (confirmAction.type === 'delete') {
          deleteMutation.mutate(confirmAction.spoolId);
        } else if (confirmAction.type === 'archive') {
          archiveMutation.mutate(confirmAction.spoolId);
        } else if (confirmAction.type === 'reset-consumed-counter') {
          resetConsumedCounterMutation.mutate(confirmAction.spoolId);
        } else {
          bulkResetConsumedCounterMutation.mutate(resetableSpoolIds);
        }
        confirmAction = null;
      }}
      onCancel={() => (confirmAction = null)}
    />{/if}

  <ColumnConfigModal
    isOpen={showColumnModal}
    onClose={() => (showColumnModal = false)}
    columns={columnConfig}
    defaultColumns={DEFAULT_COLUMNS}
    onSave={handleColumnConfigSave}
  />
  <LabelTemplatePickerModal
    isOpen={labelPickerSpoolIds !== null}
    onClose={() => (labelPickerSpoolIds = null)}
    availableSpools={filteredSpools}
    initialSelectedIds={labelPickerSpoolIds ?? []}
    {spoolmanMode}
  />
  <BulkEditSpoolsModal
    isOpen={bulkEditOpen}
    selectedCount={selectedIds.size}
    isPending={bulkUpdateMutation.isPending}
    availableLocations={storageLocations.map((l) => ({ id: l.id, name: l.name }))}
    availableMaterials={dedupeAndSort((spools ?? []).map((s) => s.material))}
    availableSubtypes={dedupeAndSort((spools ?? []).map((s) => s.subtype))}
    availableBrands={dedupeAndSort((spools ?? []).map((s) => s.brand))}
    availableCategories={dedupeAndSort((spools ?? []).map((s) => s.category))}
    availableSlicerFilaments={dedupeAndSort((spools ?? []).map((s) => s.slicer_filament))}
    availableSlicerFilamentNames={dedupeAndSort((spools ?? []).map((s) => s.slicer_filament_name))}
    onClose={() => (bulkEditOpen = false)}
    onApply={(patch) => bulkUpdateMutation.mutate({ ids: [...selectedIds], update: patch })}
  />
  {#if bulkConfirmAction}<ConfirmModal
      title={bulkConfirmAction === 'delete'
        ? t('inventory.bulk.deleteTitle')
        : bulkConfirmAction === 'archive'
          ? t('inventory.bulk.archiveTitle')
          : bulkConfirmAction === 'restore'
            ? t('inventory.bulk.restoreTitle')
            : t('inventory.bulk.resetUsageTitle')}
      message={bulkConfirmAction === 'delete'
        ? t('inventory.bulk.deleteMessage', { count: selectedIds.size })
        : bulkConfirmAction === 'archive'
          ? t('inventory.bulk.archiveMessage', { count: selectedIds.size })
          : bulkConfirmAction === 'restore'
            ? t('inventory.bulk.restoreMessage', { count: selectedIds.size })
            : t('inventory.bulk.resetUsageMessage', { count: selectedIds.size })}
      confirmText={bulkConfirmAction === 'delete'
        ? t('common.delete')
        : bulkConfirmAction === 'archive'
          ? t('inventory.archive')
          : bulkConfirmAction === 'restore'
            ? t('inventory.restore')
            : t('inventory.resetConsumedCounter')}
      variant={bulkConfirmAction === 'delete' ? 'danger' : 'warning'}
      isLoading={bulkDeleteMutation.isPending ||
        bulkArchiveMutation.isPending ||
        bulkRestoreMutation.isPending ||
        bulkResetConsumedCounterMutation.isPending}
      onConfirm={() => {
        const ids = [...selectedIds];
        if (bulkConfirmAction === 'delete') bulkDeleteMutation.mutate(ids);
        else if (bulkConfirmAction === 'archive') bulkArchiveMutation.mutate(ids);
        else if (bulkConfirmAction === 'restore') bulkRestoreMutation.mutate(ids);
        else bulkResetConsumedCounterMutation.mutate(ids);
      }}
      onCancel={() => (bulkConfirmAction = null)}
    />{/if}
  {#if csvImportOpen}<SpoolCsvImportModal
      onClose={() => (csvImportOpen = false)}
      onImported={(created) => {
        csvImportOpen = false;
        invalidateInventory(queryClient, source, false);
        showToast(
          t('inventory.csv.importSuccess', '{{count}} spools imported', { count: created }),
          'success',
        );
      }}
    />{/if}
  <LocationsModal
    open={locationsModalOpen}
    onClose={() => (locationsModalOpen = false)}
    onPickLocation={(id) => setStorageLocationFilter(String(id))}
  />
</div>
{/if}
