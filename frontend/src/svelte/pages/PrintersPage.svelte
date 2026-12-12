<script lang="ts">
  import { backdrop } from './fleet/dom';

  import { queryKeys } from '../../api/queryKeys';
  import {
    BED_TEMP_DEFAULTS,
    CHAMBER_TEMP_DEFAULTS,
    FAN_SPEED_DEFAULTS,
    NOZZLE_TEMP_DEFAULTS,
    parsePresetTriple,
  } from '../../utils/temperatureFanPresets';
  import { isActivePrintState, normalizePrintState } from '../../utils/printerState';
  import {
    Plus,
    Power,
    ChevronDown,
    Filter,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Search,
    X,
    CheckSquare,
    Printer as PrinterIcon,
    MoreHorizontal,
    SlidersHorizontal,
    LayoutGrid,
    MonitorPlay,
  } from '@lucide/svelte';
  import { api, ApiError, type PrinterStatus, type SpoolAssignment, type HMSError } from '../../api/client';
  import Card from './fleet/Card.svelte';
  import CardContent from './fleet/CardContent.svelte';
  import Button from '../Button.svelte';
  import ConfirmModal from './fleet/ConfirmModal.svelte';
  import BulkPrinterToolbar from './fleet/BulkPrinterToolbar.svelte';
  import { type PrinterState } from './fleet/BulkPrinterToolbarData';
  import EmbeddedCameraViewer from './fleet/EmbeddedCameraViewer.svelte';
  import CameraWall from './fleet/CameraWall.svelte';
  import { filterKnownHMSErrors } from './fleet/HMSErrorModalData';
  import Collapsible from './fleet/Collapsible.svelte';
  import PrinterOverview from './fleet/overview/PrinterOverview.svelte';
  import type { FleetPrinter } from './fleet/overview/overview';
  import PrinterSlicerBindings from './fleet/PrinterSlicerBindings.svelte';
  import {
    type PrinterMaintenanceInfo,
    type SortOption,
    type ViewMode,
    STATUS_GROUP_ORDER,
    STATUS_GROUP_META,
    classifyPrinterStatus,
    DRYING_PRESETS,
  } from './fleet/PrintersPageData';
  import StatusSummaryBar from './fleet/StatusSummaryBar.svelte';
  import ToolbarDropdown from './fleet/ToolbarDropdown.svelte';
  import ToolbarMenu from './fleet/ToolbarMenu.svelte';
  import PrinterCard from './fleet/PrinterCard.svelte';
  import AddPrinterModal from './fleet/AddPrinterModal.svelte';
  import PowerDropdownItem from './fleet/PowerDropdownItem.svelte';
  import { createQuery, createQueries, createMutation, queryClient } from './fleet/queries.svelte';
  import { t } from '../i18n';
  import { url } from '../router';
  import { hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { theme } from '../theme.svelte';
  import { untrack } from 'svelte';

  const location = $derived($url);
  const { resolvedMode, darkAccent, lightAccent } = $derived(theme);
  const activeAccent = $derived(resolvedMode === 'dark' ? darkAccent : lightAccent);
  const accentButtonClass = $derived(
    {
      green: 'bg-green-500 text-white hover:bg-green-400 border-green-400/60',
      teal: 'bg-teal-500 text-white hover:bg-teal-400 border-teal-400/60',
      blue: 'bg-blue-500 text-white hover:bg-blue-400 border-blue-400/60',
      orange: 'bg-orange-500 text-white hover:bg-orange-400 border-orange-400/60',
      purple: 'bg-purple-500 text-white hover:bg-purple-400 border-purple-400/60',
      red: 'bg-red-500 text-white hover:bg-red-400 border-red-400/60',
    }[activeAccent],
  );
  let showAddModal = $state.raw(false);
  let hideDisconnected = $state.raw(
    untrack(() => {
      return localStorage.getItem('hideDisconnectedPrinters') === 'true';
    }),
  );
  let showPowerDropdown = $state.raw(false);
  let poweringOn = $state.raw<number | null>(null);
  let sortBy = $state.raw<SortOption>(
    untrack(() => {
      return (localStorage.getItem('printerSortBy') as SortOption) || 'name';
    }),
  );
  let sortAsc = $state.raw<boolean>(
    untrack(() => {
      return localStorage.getItem('printerSortAsc') !== 'false';
    }),
  );
  let cardSize = $state.raw<number>(
    untrack(() => {
      const saved = localStorage.getItem('printerCardSize');
      return saved ? parseInt(saved, 10) : 2;
    }),
  );
  let pageView = $state.raw<'cards' | 'camwall'>(
    untrack(() => {
      return localStorage.getItem('printerPageView') === 'camwall' ? 'camwall' : 'cards';
    }),
  );
  let camWallMaxLive = $state.raw<number>(
    untrack(() => {
      const saved = parseInt(localStorage.getItem('camWallMaxLive') || '', 10);
      return Number.isFinite(saved) && saved > 0 ? saved : 4;
    }),
  );
  let camWallSnapshotSec = $state.raw<number>(
    untrack(() => {
      const saved = parseInt(localStorage.getItem('camWallSnapshotSec') || '', 10);
      return Number.isFinite(saved) && saved > 0 ? saved : 8;
    }),
  );
  let camWallStatusMode = $state.raw<'off' | 'compact' | 'full'>(
    untrack(() => {
      const saved = localStorage.getItem('camWallStatusMode');
      return saved === 'off' || saved === 'compact' || saved === 'full' ? saved : 'full';
    }),
  );
  const viewMode: ViewMode = $derived(cardSize === 1 ? 'compact' : 'expanded');
  let compactDrilldownPrinterId = $state.raw<number | null>(null);
  let commandDeckControlsPrinterId = $state.raw<number | null>(null);
  let commandDeckSelectedPrinterId = $state.raw<number | null>(null);
  const scrollPrinterIntoView = (printerId: number) => {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const card = document.getElementById(`printer-card-${printerId}`);
        if (!card) return;
        const fixedHeaderHeight = document.querySelector('header')?.getBoundingClientRect().height ?? 56;
        const top = card.getBoundingClientRect().top + window.scrollY - fixedHeaderHeight - 16;
        window.scrollTo({
          top: Math.max(0, top),
          behavior: 'smooth',
        });
      });
    });
  };
  const openCompactCard = (printerId: number) => {
    compactDrilldownPrinterId = printerId;
    cardSize = 2;
    localStorage.setItem('printerCardSize', '2');
    scrollPrinterIntoView(printerId);
  };
  const returnToCompactCards = () => {
    const printerId = compactDrilldownPrinterId;
    compactDrilldownPrinterId = null;
    commandDeckControlsPrinterId = null;
    cardSize = 1;
    localStorage.setItem('printerCardSize', '1');
    if (printerId != null) {
      scrollPrinterIntoView(printerId);
    }
  };
  let search = $state.raw('');
  let statusFilter = $state.raw<string>('all');
  let locationFilter = $state.raw<string>('all');
  let statusCacheVersion = $state.raw(0);
  let collapsedSections = $state.raw<Record<string, boolean>>(
    untrack(() => {
      try {
        const saved = localStorage.getItem('printerCollapsedSections');
        return saved ? JSON.parse(saved) : {};
      } catch {
        return {};
      }
    }),
  );
  let embeddedCameraPrinters = $state.raw<
    Map<
      number,
      {
        id: number;
        name: string;
      }
    >
  >(
    untrack(() => {
      const saved = localStorage.getItem('openEmbeddedCameras');
      if (saved) {
        try {
          const cameras = JSON.parse(saved) as Array<{
            id: number;
            name: string;
          }>;
          return new Map(cameras.map((c) => [c.id, c]));
        } catch {
          return new Map();
        }
      }
      return new Map();
    }),
  );
  $effect(() => {
    void [embeddedCameraPrinters];
    return untrack(() => {
      const cameras = Array.from(embeddedCameraPrinters.values());
      if (cameras.length > 0) {
        localStorage.setItem('openEmbeddedCameras', JSON.stringify(cameras));
      } else {
        localStorage.removeItem('openEmbeddedCameras');
      }
    });
  });
  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers, isLoading } = $derived(printersQuery.current);
  createQueries(() =>
    (printers ?? []).map((printer) => ({
      queryKey: queryKeys.printerStatus(printer.id),
      queryFn: () => api.getPrinterStatus(printer.id),
      refetchInterval: 30000,
    })),
  );
  const settingsQuery = createQuery(() => ({
    queryKey: ['ui-preferences'],
    queryFn: api.getUiPreferences,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const effectiveNozzleTempPresets = $derived.by(() =>
    parsePresetTriple(settings?.nozzle_temp_presets, NOZZLE_TEMP_DEFAULTS, 0, 320),
  );
  const effectiveBedTempPresets = $derived.by(() =>
    parsePresetTriple(settings?.bed_temp_presets, BED_TEMP_DEFAULTS, 0, 140),
  );
  const effectiveChamberTempPresets = $derived.by(() =>
    parsePresetTriple(settings?.chamber_temp_presets, CHAMBER_TEMP_DEFAULTS, 0, 60),
  );
  const effectiveFanSpeedPresets = $derived.by(() =>
    parsePresetTriple(settings?.fan_speed_presets, FAN_SPEED_DEFAULTS, 0, 100),
  );
  const effectiveDryingPresets = $derived.by(() => {
    if (settings?.drying_presets) {
      try {
        const userPresets = JSON.parse(settings.drying_presets);
        if (typeof userPresets === 'object' && userPresets !== null && Object.keys(userPresets).length > 0) {
          return {
            ...DRYING_PRESETS,
            ...userPresets,
          };
        }
      } catch {}
    }
    return DRYING_PRESETS;
  });
  $effect(() => {
    void [settings?.camera_view_mode, embeddedCameraPrinters.size];
    return untrack(() => {
      if (settings?.camera_view_mode === 'window' && embeddedCameraPrinters.size > 0) {
        embeddedCameraPrinters = new Map();
      }
    });
  });
  const smartPlugsQuery = createQuery(() => ({
    queryKey: ['smart-plugs'],
    queryFn: api.getSmartPlugs,
  }));
  const { data: smartPlugs } = $derived(smartPlugsQuery.current);
  const maintenanceOverviewQuery = createQuery(() => ({
    queryKey: ['maintenanceOverview'],
    queryFn: api.getMaintenanceOverview,
    staleTime: 60 * 1000,
  }));
  const { data: maintenanceOverview } = $derived(maintenanceOverviewQuery.current);
  const spoolmanStatusQuery = createQuery(() => ({
    queryKey: ['spoolman-status'],
    queryFn: api.getSpoolmanStatus,
    staleTime: 60 * 1000,
  }));
  const { data: spoolmanStatus } = $derived(spoolmanStatusQuery.current);
  const spoolmanEnabled = $derived(spoolmanStatus?.enabled && spoolmanStatus?.connected);
  const spoolmanSettingsQuery = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
    enabled: !!spoolmanEnabled,
    staleTime: 60 * 1000,
  }));
  const { data: spoolmanSettings } = $derived(spoolmanSettingsQuery.current);
  const spoolmanSyncMode = $derived(spoolmanSettings?.spoolman_sync_mode);
  const unlinkedSpoolsQuery = createQuery(() => ({
    queryKey: ['unlinked-spools'],
    queryFn: api.getUnlinkedSpools,
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: unlinkedSpools } = $derived(unlinkedSpoolsQuery.current);
  const hasUnlinkedSpools = $derived(unlinkedSpools && unlinkedSpools.length > 0);
  const linkedSpoolsDataQuery = createQuery(() => ({
    queryKey: ['linked-spools'],
    queryFn: api.getLinkedSpools,
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: linkedSpoolsData } = $derived(linkedSpoolsDataQuery.current);
  const linkedSpools = $derived(linkedSpoolsData?.linked);
  const spoolAssignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments'],
    queryFn: () => api.getAssignments(),
    enabled: hasPermission('inventory:view_assignments'),
    staleTime: 30 * 1000,
  }));
  const { data: spoolAssignments } = $derived(spoolAssignmentsQuery.current);
  const unassignMutation = createMutation({
    mutationFn: ({ printerId, amsId, trayId }: { printerId: number; amsId: number; trayId: number }) =>
      api.unassignSpool(printerId, amsId, trayId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['spool-assignments'],
      });
    },
  });
  const spoolmanSpoolsQuery = createQuery(() => ({
    queryKey: ['spoolman-inventory-spools'],
    queryFn: () => api.getSpoolmanInventorySpools(false),
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: spoolmanSpools, isLoading: spoolmanSpoolsLoading } = $derived(spoolmanSpoolsQuery.current);
  const spoolmanSlotAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: spoolmanSlotAssignments, isLoading: spoolmanAssignmentsLoading } = $derived(
    spoolmanSlotAssignmentsQuery.current,
  );
  const unassignSpoolmanMutation = createMutation({
    mutationFn: (spoolmanSpoolId: number) => api.unassignSpoolmanSlot(spoolmanSpoolId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['spoolman-inventory-spools'],
      });
      queryClient.invalidateQueries({
        queryKey: ['spoolman-slot-assignments'],
      });
    },
  });
  const getAssignment = (
    printerId: number,
    amsId: number | string,
    trayId: number | string,
  ): SpoolAssignment | undefined => {
    return spoolAssignments?.find(
      (a) => a.printer_id === printerId && a.ams_id === Number(amsId) && a.tray_id === Number(trayId),
    );
  };
  const maintenanceByPrinter = $derived(
    maintenanceOverview?.reduce(
      (acc, overview) => {
        acc[overview.printer_id] = {
          due_count: overview.due_count,
          warning_count: overview.warning_count,
          total_print_hours: overview.total_print_hours,
        };
        return acc;
      },
      {} as Record<number, PrinterMaintenanceInfo>,
    ) || {},
  );
  const smartPlugByPrinter = $derived(
    smartPlugs?.reduce(
      (acc, plug) => {
        if (plug.printer_id) {
          acc[plug.printer_id] = plug;
        }
        return acc;
      },
      {} as Record<number, (typeof smartPlugs)[0]>,
    ) || {},
  );
  const addMutation = createMutation({
    mutationFn: api.createPrinter,
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['printers'],
      });
      queryClient.invalidateQueries({
        queryKey: ['maintenanceOverview'],
      });
      showAddModal = false;
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.code === 'printer_connection_failed') {
        showToast($t('printers.toast.connectionFailedNotAdded'), 'error');
        return;
      }
      showToast(error.message || $t('printers.toast.failedToAdd'), 'error');
    },
  });
  const powerOnMutation = createMutation({
    mutationFn: (plugId: number) => api.controlSmartPlug(plugId, 'on'),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['smart-plugs'],
      });
      poweringOn = null;
    },
    onError: () => {
      poweringOn = null;
    },
  });
  let selectedPrinterIds = $state.raw<Set<number>>(new Set());
  let isSelectionMode = $state.raw(false);
  let bulkConfirmAction = $state.raw<'stop' | 'pause' | 'clearPlate' | null>(null);
  let bulkActionPending = $state.raw(false);
  const selectionMode = $derived(isSelectionMode || selectedPrinterIds.size > 0);
  const toggleSelect = (id: number) => {
    selectedPrinterIds = ((prev: typeof selectedPrinterIds) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    })(selectedPrinterIds);
  };
  const clearSelection = () => {
    selectedPrinterIds = new Set();
    isSelectionMode = false;
  };
  $effect(() => {
    void [selectionMode, clearSelection];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape' && selectionMode) {
          clearSelection();
        }
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  const executeBulkAction = async (action: 'stop' | 'pause' | 'resume' | 'clearPlate' | 'clearHMS') => {
    bulkActionPending = true;
    const ids = Array.from(selectedPrinterIds);
    const applicableIds = ids.filter((id) => {
      const status = queryClient.getQueryData<{
        connected: boolean;
        state: string | null;
        hms_errors?: HMSError[];
      }>(queryKeys.printerStatus(id));
      if (!status?.connected) return false;
      const printer = printers?.find((item) => item.id === id);
      if (!printer) return false;
      const capabilities = printer.capabilities;
      const printState = normalizePrintState(status.state);
      switch (action) {
        case 'stop':
          return capabilities?.cancel !== false && isActivePrintState(status.state);
        case 'pause':
          return capabilities?.pause !== false && printState === 'printing';
        case 'resume':
          return capabilities?.resume !== false && printState === 'paused';
        case 'clearPlate':
          return !!(
            status as {
              awaiting_plate_clear?: boolean;
            }
          ).awaiting_plate_clear;
        case 'clearHMS':
          return (
            printer.provider !== 'moonraker' &&
            !!status.hms_errors &&
            filterKnownHMSErrors(status.hms_errors).length > 0
          );
        default:
          return false;
      }
    });
    if (applicableIds.length === 0) {
      showToast($t('printers.bulk.noneApplicable'), 'error');
      bulkActionPending = false;
      bulkConfirmAction = null;
      return;
    }
    const apiCall = {
      stop: api.stopPrint,
      pause: api.pausePrint,
      resume: api.resumePrint,
      clearPlate: api.clearPlate,
      clearHMS: api.clearHMSErrors,
    }[action];
    const results = await Promise.allSettled(applicableIds.map((id) => apiCall(id)));
    const succeeded = results.filter((r) => r.status === 'fulfilled').length;
    const failed = results.filter((r) => r.status === 'rejected').length;
    if (failed === 0) {
      showToast(
        $t('printers.bulk.success', {
          action: $t(`printers.bulk.actions.${action}`),
          count: succeeded,
        }),
      );
    } else {
      showToast(
        $t('printers.bulk.partial', {
          succeeded,
          failed,
        }),
        'error',
      );
    }
    applicableIds.forEach((id) => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(id),
      });
    });
    bulkActionPending = false;
    bulkConfirmAction = null;
  };
  const handleBulkAction = (action: 'stop' | 'pause' | 'resume' | 'clearPlate' | 'clearHMS') => {
    if (action === 'stop' || action === 'pause' || action === 'clearPlate') {
      bulkConfirmAction = action;
    } else {
      executeBulkAction(action);
    }
  };
  const toggleHideDisconnected = () => {
    const newValue = !hideDisconnected;
    hideDisconnected = newValue;
    localStorage.setItem('hideDisconnectedPrinters', String(newValue));
  };
  const handleSortChange = (newSort: SortOption) => {
    sortBy = newSort;
    localStorage.setItem('printerSortBy', newSort);
  };
  const toggleSortDirection = () => {
    const newAsc = !sortAsc;
    sortAsc = newAsc;
    localStorage.setItem('printerSortAsc', String(newAsc));
  };
  const getGridClasses = () => {
    switch (cardSize) {
      case 1:
        return 'grid-cols-1 sm:grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5';
      case 2:
        return 'grid-cols-1 md:grid-cols-2 xl:grid-cols-3';
      case 3:
        return 'grid-cols-1 lg:grid-cols-2';
      case 4:
        return 'grid-cols-1';
      default:
        return 'grid-cols-1 md:grid-cols-2 xl:grid-cols-3';
    }
  };
  const cardSizeLabels = $derived(['S', 'M', 'L', 'XL']);
  $effect(() => {
    void [queryClient];
    return untrack(() => {
      const unsubscribe = queryClient.getQueryCache().subscribe((event) => {
        if (
          event.type === 'updated' &&
          Array.isArray(event.query.queryKey) &&
          event.query.queryKey[0] === 'printerStatus'
        ) {
          statusCacheVersion = statusCacheVersion + 1;
        }
      });
      return unsubscribe;
    });
  });
  const showingOverview = $derived(commandDeckControlsPrinterId == null && !/^#slicer-binding-\d+$/.test(location.hash));
  // A failed job is terminal for bulk controls, but distinct from a successful
  // job in the overview. Actionable hardware errors still take precedence.
  function displayState(status: Parameters<typeof classifyPrinterStatus>[0], supportsHms: boolean): FleetPrinter['state'] {
    const state = classifyPrinterStatus(status, supportsHms);
    return showingOverview && state === 'finished' && normalizePrintState(status?.state) === 'failed' ? 'failed' : state;
  }
  const filteredPrinters = $derived.by(() => {
    void statusCacheVersion;
    if (!printers) return [];
    let result = printers;
    if (search.trim()) {
      const q = search.trim().toLowerCase();
      result = result.filter(
        (p) =>
          p.name.toLowerCase().includes(q) ||
          (p.model || '').toLowerCase().includes(q) ||
          (p.location || '').toLowerCase().includes(q) ||
          (p.serial_number || '').toLowerCase().includes(q),
      );
    }
    if (locationFilter !== 'all') {
      result = result.filter((p) => (p.location || '') === locationFilter);
    }
    if (statusFilter !== 'all') {
      result = result.filter((p) => {
        const status = queryClient.getQueryData<{
          connected: boolean;
          state: string | null;
          hms_errors?: HMSError[];
        }>(queryKeys.printerStatus(p.id));
        if (!status?.connected) return statusFilter === 'offline';
        return displayState(status, p.provider !== 'moonraker') === statusFilter;
      });
    }
    return result;
  });
  const availableLocations = $derived.by(() => {
    if (!printers) return [];
    return [...new Set(printers.map((p) => p.location || '').filter(Boolean))].sort();
  });
  const sortedPrinters = $derived.by(() => {
    void statusCacheVersion;
    const sorted = [...filteredPrinters];
    switch (sortBy) {
      case 'name':
        sorted.sort((a, b) => a.name.localeCompare(b.name));
        break;
      case 'model':
        sorted.sort((a, b) => (a.model || '').localeCompare(b.model || ''));
        break;
      case 'location':
        sorted.sort((a, b) => {
          const locA = a.location || '';
          const locB = b.location || '';
          if (!locA && locB) return 1;
          if (locA && !locB) return -1;
          return locA.localeCompare(locB) || a.name.localeCompare(b.name);
        });
        break;
      case 'status':
        sorted.sort((a, b) => {
          const statusA = queryClient.getQueryData<{
            connected: boolean;
            state: string | null;
            hms_errors?: HMSError[];
          }>(queryKeys.printerStatus(a.id));
          const statusB = queryClient.getQueryData<{
            connected: boolean;
            state: string | null;
            hms_errors?: HMSError[];
          }>(queryKeys.printerStatus(b.id));
          const priorities: Record<FleetPrinter['state'], number> = {
            error: 0,
            failed: 0,
            printing: 1,
            paused: 2,
            finished: 3,
            idle: 4,
            offline: 5,
          };
          return (
            priorities[displayState(statusA, a.provider !== 'moonraker')] -
            priorities[displayState(statusB, b.provider !== 'moonraker')]
          );
        });
        break;
      case 'eta':
        sorted.sort((a, b) => {
          const statusA = queryClient.getQueryData<{
            connected: boolean;
            state: string | null;
            remaining_time: number | null;
          }>(queryKeys.printerStatus(a.id));
          const statusB = queryClient.getQueryData<{
            connected: boolean;
            state: string | null;
            remaining_time: number | null;
          }>(queryKeys.printerStatus(b.id));
          const tier = (s: typeof statusA) => {
            if (!s?.connected) return 3;
            if (
              normalizePrintState(s.state) === 'printing' &&
              s.remaining_time != null &&
              s.remaining_time > 0
            )
              return 0;
            if (normalizePrintState(s.state) === 'printing') return 1;
            return 2;
          };
          const ta = tier(statusA);
          const tb = tier(statusB);
          if (ta !== tb) return ta - tb;
          if (ta === 0) {
            const diff = (statusA!.remaining_time ?? 0) - (statusB!.remaining_time ?? 0);
            if (diff !== 0) return diff;
          }
          return a.name.localeCompare(b.name);
        });
        break;
    }
    if (!sortAsc) {
      sorted.reverse();
    }
    return sorted;
  });
  const selectAll = () => {
    selectedPrinterIds = new Set(sortedPrinters.map((p) => p.id));
    isSelectionMode = true;
  };
  const selectByState = (state: PrinterState) => {
    selectedPrinterIds = ((prev: typeof selectedPrinterIds) => {
      const next = new Set(prev);
      sortedPrinters.forEach((p) => {
        const status = queryClient.getQueryData<{
          connected: boolean;
          state: string | null;
          hms_errors?: HMSError[];
        }>(queryKeys.printerStatus(p.id));
        if (classifyPrinterStatus(status, p.provider !== 'moonraker') === state) next.add(p.id);
      });
      return next;
    })(selectedPrinterIds);
    isSelectionMode = true;
  };
  const selectByLocation = (location: string) => {
    selectedPrinterIds = ((prev: typeof selectedPrinterIds) => {
      const next = new Set(prev);
      sortedPrinters.filter((p) => (p.location || '') === location).forEach((p) => next.add(p.id));
      return next;
    })(selectedPrinterIds);
    isSelectionMode = true;
  };
  const selectByModel = (model: string) => {
    selectedPrinterIds = ((prev: typeof selectedPrinterIds) => {
      const next = new Set(prev);
      sortedPrinters.filter((p) => (p.model || 'Unknown') === model).forEach((p) => next.add(p.id));
      return next;
    })(selectedPrinterIds);
    isSelectionMode = true;
  };
  const toggleSectionCollapse = (key: string) => {
    collapsedSections = ((prev: typeof collapsedSections) => {
      const next = {
        ...prev,
        [key]: !prev[key],
      };
      try {
        localStorage.setItem('printerCollapsedSections', JSON.stringify(next));
      } catch {}
      return next;
    })(collapsedSections);
  };
  const groupedPrinters = $derived.by(() => {
    void statusCacheVersion;
    if (sortBy === 'name' || sortBy === 'eta') return null;
    const groups: Record<string, typeof sortedPrinters> = {};
    if (sortBy === 'location') {
      sortedPrinters.forEach((printer) => {
        const location = printer.location || 'Ungrouped';
        if (!groups[location]) groups[location] = [];
        groups[location].push(printer);
      });
    } else if (sortBy === 'model') {
      sortedPrinters.forEach((printer) => {
        const model = printer.model || 'Unknown';
        if (!groups[model]) groups[model] = [];
        groups[model].push(printer);
      });
    } else if (sortBy === 'status') {
      sortedPrinters.forEach((printer) => {
        const status = queryClient.getQueryData<{
          connected: boolean;
          state: string | null;
          hms_errors?: HMSError[];
        }>(queryKeys.printerStatus(printer.id));
        const group = classifyPrinterStatus(status, printer.provider !== 'moonraker');
        if (!groups[group]) groups[group] = [];
        groups[group].push(printer);
      });
    }
    return groups;
  });
  const toolbarRef: { current: HTMLDivElement | null } = { current: null };
  const expandedToolbarControlsRef: { current: HTMLDivElement | null } = { current: null };
  const expandedToolbarWidthRef = { current: 0 };
  let compactToolbar = $state.raw(false);
  const measureToolbar = () => {
    const toolbar = toolbarRef.current;
    if (!toolbar) return;
    const measuredControlsWidth = expandedToolbarControlsRef.current?.offsetWidth;
    if (measuredControlsWidth) {
      expandedToolbarWidthRef.current = measuredControlsWidth;
    }
    const searchMinimumWidth = 220;
    const gapWidth = 8;
    const shouldCompact =
      expandedToolbarWidthRef.current > 0 &&
      toolbar.clientWidth < expandedToolbarWidthRef.current + searchMinimumWidth + gapWidth;
    compactToolbar = compactToolbar === shouldCompact ? compactToolbar : shouldCompact;
  };
  const smartPlugCount = $derived(Object.keys(smartPlugByPrinter).length);
  $effect(() => {
    void [measureToolbar, printers?.length, availableLocations.length, hideDisconnected, smartPlugCount];
    return untrack(() => {
      measureToolbar();
      const toolbar = toolbarRef.current;
      if (!toolbar) return;
      if (typeof ResizeObserver === 'undefined') {
        window.addEventListener('resize', measureToolbar);
        return () => window.removeEventListener('resize', measureToolbar);
      }
      const resizeObserver = new ResizeObserver(() => measureToolbar());
      resizeObserver.observe(toolbar);
      window.addEventListener('resize', measureToolbar);
      return () => {
        resizeObserver.disconnect();
        window.removeEventListener('resize', measureToolbar);
      };
    });
  });
  const fleet = $derived.by(() => {
    void statusCacheVersion;
    const counts: Record<FleetPrinter['state'], number> = {
      printing: 0, paused: 0, error: 0, failed: 0, idle: 0, finished: 0, offline: 0,
    };
    const byId = new Map((printers ?? []).map(printer => {
      const status = queryClient.getQueryData<PrinterStatus>(queryKeys.printerStatus(printer.id));
      const state = displayState(status, printer.provider !== 'moonraker');
      if (status) counts[state]++;
      return [printer.id, { printer, status, state }];
    }));
    const visible = sortedPrinters.map(p => byId.get(p.id)!).filter(item => !hideDisconnected || item.status?.connected);
    return { counts, visible };
  });
  const controlPrinters = $derived(
    printers?.filter((printer) => printer.id === commandDeckControlsPrinterId) ?? [],
  );
</script>

{#snippet renderFilterControls(inMenu?: boolean)}
  {#if printers && printers.length > 0}<ToolbarDropdown
      value={statusFilter}
      onChange={(value) => {
        statusFilter = value;
      }}
      fullWidth={inMenu}
      options={[
        {
          value: 'all',
          label: $t('printers.filter.allStatuses'),
        },
        {
          value: 'printing',
          label: $t('printers.status.printing'),
        },
        {
          value: 'paused',
          label: $t('printers.status.paused'),
        },
        {
          value: 'idle',
          label: $t('printers.status.idle'),
        },
        {
          value: 'finished',
          label: $t('printers.status.finished'),
        },
        {
          value: 'error',
          label: $t('printers.status.error'),
        },
        {
          value: 'offline',
          label: $t('printers.status.offline'),
        },
      ]}
    />{/if}

  {#if printers && printers.length > 0 && availableLocations.length > 0}<ToolbarDropdown
      value={locationFilter}
      onChange={(value) => {
        locationFilter = value;
      }}
      fullWidth={inMenu}
      options={[
        {
          value: 'all',
          label: $t('printers.filter.allLocations'),
        },
        ...availableLocations.map((loc) => ({
          value: loc,
          label: loc,
        })),
      ]}
    />{/if}

  <button
    type="button"
    onclick={toggleHideDisconnected}
    aria-pressed={hideDisconnected}
    class={`h-8 px-2 rounded-lg border text-sm font-medium transition-colors ${inMenu ? 'w-full' : ''} ${hideDisconnected ? 'bg-bambu-green border-bambu-green text-white' : 'bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary'}`}
  >
    {$t('printers.hideOffline')}
  </button>
{/snippet}
{#snippet renderViewControls(inMenu?: boolean)}
  <div class={`flex items-center gap-1 ${inMenu ? 'w-full' : ''}`}>
    <ToolbarDropdown
      value={sortBy}
      onChange={handleSortChange}
      fullWidth={inMenu}
      options={[
        {
          value: 'name',
          label: $t('printers.sort.name'),
        },
        {
          value: 'status',
          label: $t('printers.sort.status'),
        },
        {
          value: 'model',
          label: $t('printers.sort.model'),
        },
        {
          value: 'location',
          label: $t('printers.sort.location'),
        },
        {
          value: 'eta',
          label: $t('printers.sort.eta'),
        },
      ]}
    />
    <button
      onclick={toggleSortDirection}
      class="h-8 shrink-0 px-2 rounded-lg border bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center justify-center"
      title={sortAsc ? $t('printers.sort.descending') : $t('printers.sort.ascending')}
    >
      {#if sortAsc}<ArrowUp class="w-4 h-4 text-white" />{:else}<ArrowDown class="w-4 h-4 text-white" />{/if}
    </button>
  </div>

  <div
    class={`flex h-8 items-center bg-bambu-dark rounded-lg border border-bambu-dark-tertiary ${inMenu ? 'w-full' : ''}`}
  >
    <button
      type="button"
      onclick={() => {
        pageView = 'cards';
        localStorage.setItem('printerPageView', 'cards');
      }}
      class={`flex h-full items-center gap-1 rounded-l-lg px-2 text-xs font-medium transition-colors ${inMenu ? 'flex-1 justify-center' : ''} ${pageView === 'cards' ? 'bg-bambu-green text-white' : 'text-white hover:bg-bambu-dark-tertiary'}`}
      title={$t('printers.pageView.cards')}
      aria-pressed={pageView === 'cards'}
    >
      <LayoutGrid class="w-3.5 h-3.5" />
      {#if inMenu}<span>{$t('printers.pageView.cards')}</span>{/if}
    </button>
    <button
      type="button"
      onclick={() => {
        pageView = 'camwall';
        localStorage.setItem('printerPageView', 'camwall');
      }}
      class={`flex h-full items-center gap-1 rounded-r-lg px-2 text-xs font-medium transition-colors ${inMenu ? 'flex-1 justify-center' : ''} ${pageView === 'camwall' ? 'bg-bambu-green text-white' : 'text-white hover:bg-bambu-dark-tertiary'}`}
      title={$t('printers.pageView.camWall')}
      aria-pressed={pageView === 'camwall'}
      disabled={!hasPermission('camera:view')}
    >
      <MonitorPlay class="w-3.5 h-3.5" />
      {#if inMenu}<span>{$t('printers.pageView.camWall')}</span>{/if}
    </button>
  </div>

  <div
    class={`flex h-8 items-center bg-bambu-dark rounded-lg border border-bambu-dark-tertiary ${pageView === 'camwall' ? 'opacity-40 pointer-events-none' : ''} ${inMenu ? 'w-full' : ''}`}
  >
    {#each cardSizeLabels as label, index (label)}
      {@const size = index + 1}
      {@const isSelected = cardSize === size}
      <button
        onclick={() => {
          compactDrilldownPrinterId = null;
          cardSize = size;
          localStorage.setItem('printerCardSize', String(size));
        }}
        class={`h-full px-2 text-xs font-medium transition-colors ${inMenu ? 'flex-1' : ''} ${index === 0 ? 'rounded-l-lg' : ''} ${index === cardSizeLabels.length - 1 ? 'rounded-r-lg' : ''} ${isSelected ? 'bg-bambu-green text-white' : 'text-white hover:bg-bambu-dark-tertiary'}`}
        title={label === 'S'
          ? $t('printers.cardSize.small')
          : label === 'M'
            ? $t('printers.cardSize.medium')
            : label === 'L'
              ? $t('printers.cardSize.large')
              : $t('printers.cardSize.extraLarge')}
      >
        {label}
      </button>
    {/each}
  </div>
{/snippet}
{#snippet renderActionControls(inMenu?: boolean)}
  <button
    onclick={() => {
      if (selectionMode) clearSelection();
      else isSelectionMode = true;
    }}
    class={`h-8 px-2 rounded-lg border transition-colors ${inMenu ? 'w-full justify-center gap-1.5 text-sm font-medium flex items-center' : ''} ${selectionMode ? 'bg-bambu-green border-bambu-green text-white' : 'bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary'}`}
    title={$t('printers.bulk.select')}
    disabled={!hasPermission('printers:control')}
  >
    <CheckSquare class="w-4 h-4" />
    {#if inMenu}<span>{$t('printers.bulk.select')}</span>{/if}
  </button>

  {#if hideDisconnected && Object.keys(smartPlugByPrinter).length > 0}<div
      class={`relative ${inMenu ? 'w-full' : ''}`}
    >
      <button
        onclick={() => (showPowerDropdown = !showPowerDropdown)}
        class={`h-8 flex items-center gap-1.5 px-2 text-sm rounded-lg border transition-colors ${inMenu ? 'w-full justify-between bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary hover:text-white' : 'bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary'}`}
      >
        <span class="flex items-center gap-1.5">
          <Power class="w-4 h-4" />
          {$t('printers.powerOn')}
        </span>
        <ChevronDown class={`w-3 h-3 transition-transform ${showPowerDropdown ? 'rotate-180' : ''}`} />
      </button>
      {#if showPowerDropdown}
        <div class="fixed inset-0 z-10" use:backdrop={() => (showPowerDropdown = false)}></div>
        <div
          class="absolute right-0 mt-2 w-56 bg-white dark:bg-bambu-dark-secondary border border-gray-200 dark:border-bambu-dark-tertiary rounded-lg shadow-lg z-20 py-1"
        >
          <div
            class="px-3 py-2 text-xs text-gray-500 dark:text-bambu-gray border-b border-gray-200 dark:border-bambu-dark-tertiary"
          >
            {$t('printers.offlinePrintersWithPlugs')}
          </div>
          {#each printers?.filter((p) => smartPlugByPrinter[p.id]) as printer (printer.id)}
            <PowerDropdownItem
              {printer}
              plug={smartPlugByPrinter[printer.id]}
              onPowerOn={(plugId) => {
                poweringOn = plugId;
                powerOnMutation.mutate(plugId);
              }}
              isPowering={poweringOn === smartPlugByPrinter[printer.id]?.id}
            />
          {/each}
          {#if printers?.filter((p) => smartPlugByPrinter[p.id]).length === 0}<div
              class="px-3 py-2 text-sm text-bambu-gray"
            >
              No printers with smart plugs
            </div>{/if}
        </div>
      {/if}
    </div>{/if}
  <Button
    onclick={() => (showAddModal = true)}
    disabled={!hasPermission('printers:create')}
    title={!hasPermission('printers:create') ? $t('printers.permission.noAdd') : undefined}
    class={`!h-8 !min-h-8 px-2 py-0 ${inMenu ? 'w-full' : ''}`}
  >
    <Plus class="w-4 h-4" />
    {$t('printers.addPrinter')}
  </Button>
{/snippet}
{#if showingOverview}
  <PrinterOverview
    printers={fleet.visible}
    counts={fleet.counts}
    ascending={sortAsc}
    onReverse={toggleSortDirection}
    timeFormat={settings?.time_format || 'system'}
    inventory={{ assignments: spoolAssignments, spools: spoolmanSpools, slots: spoolmanSlotAssignments, linked: linkedSpools }}
    maxLive={camWallMaxLive}
    snapshotMs={camWallSnapshotSec * 1000}
    totalPrinters={printers?.length ?? 0}
    {isLoading}
    {search}
    {statusFilter}
    {locationFilter}
    {availableLocations}
    hideOffline={hideDisconnected}
    {sortBy}
    canAdd={hasPermission('printers:create')}
    onSearchChange={(value) => {
      search = value;
    }}
    onStatusFilterChange={(value) => {
      statusFilter = value;
    }}
    onLocationFilterChange={(value) => {
      locationFilter = value;
    }}
    onHideOfflineChange={toggleHideDisconnected}
    onSortChange={handleSortChange}
    onAddPrinter={() => (showAddModal = true)}
    initialSelectedPrinterId={commandDeckSelectedPrinterId}
    onOpenControls={(printerId) => {
      commandDeckSelectedPrinterId = printerId;
      commandDeckControlsPrinterId = printerId;
      window.scrollTo(0, 0);
    }}
  />
  {#if showAddModal}<AddPrinterModal
      onClose={() => (showAddModal = false)}
      onAdd={(data) => addMutation.mutate(data)}
      existingSerials={printers?.flatMap((p) => (p.serial_number ? [p.serial_number] : [])) || []}
    />{/if}
{:else}<div class="p-4 md:p-8">
    {#if commandDeckControlsPrinterId != null}<div
        class="mx-auto mb-4 flex max-w-3xl flex-wrap items-center gap-3"
      >
        <Button
          variant="secondary"
          onclick={() => {
            commandDeckControlsPrinterId = null;
            window.scrollTo(0, 0);
          }}
        >
          <ArrowLeft class="h-4 w-4" />
          {$t('common.back')}
        </Button>
        <h1 class="text-2xl font-semibold text-white">{controlPrinters[0]?.name ?? $t('printers.title')}</h1>
      </div>{:else}<div class="space-y-3 mb-6">
        <div>
          <h1 class="text-2xl font-bold text-white flex items-center gap-3">
            <PrinterIcon class="w-7 h-7 text-bambu-green" />
            {$t('printers.title')}
          </h1>
          <StatusSummaryBar {printers} />
        </div>
        <div bind:this={toolbarRef.current} class="relative flex items-center gap-2">
          {#if printers && printers.length > 0}<div class="relative min-w-0 flex-1">
              <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50" />
              <input
                type="search"
                name="printer-search"
                autocomplete="off"
                data-1p-ignore
                data-lpignore="true"
                value={search}
                oninput={(e) => (search = e.currentTarget.value)}
                placeholder={$t('printers.search')}
                aria-label={$t('printers.search')}
                class="w-full h-8 pl-9 pr-8 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
              />
              {#if search}<button
                  type="button"
                  aria-label={$t('common.clear')}
                  onclick={() => (search = '')}
                  class="absolute right-3 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
                >
                  <X class="w-4 h-4" />
                </button>{/if}
            </div>{/if}
          <div
            bind:this={expandedToolbarControlsRef.current}
            aria-hidden={compactToolbar}
            inert={compactToolbar}
            class={`${compactToolbar ? 'absolute -left-[9999px] top-0 flex w-max pointer-events-none opacity-0' : 'flex'} ml-auto items-center justify-end gap-2 flex-nowrap [&>*]:shrink-0`}
          >
            <div class="h-6 w-px bg-bambu-dark-tertiary"></div>
            <div class="flex items-center gap-2">{@render renderFilterControls()}</div>
            <div class="h-6 w-px bg-bambu-dark-tertiary"></div>
            <div class="flex items-center gap-2">{@render renderViewControls()}</div>
            <div class="h-6 w-px bg-bambu-dark-tertiary"></div>
            <div class="flex items-center gap-2">{@render renderActionControls()}</div>
          </div>

          {#if compactToolbar}<div class="ml-auto flex items-center justify-end gap-1">
              <ToolbarMenu label={$t('printers.toolbar.filters', 'Filters')}>
                {#snippet icon()}<Filter class="w-4 h-4" />{/snippet}
                <div class="flex w-48 flex-col gap-2">{@render renderFilterControls(true)}</div>
              </ToolbarMenu>
              <ToolbarMenu label={$t('printers.toolbar.view', 'View')}>
                {#snippet icon()}<SlidersHorizontal class="w-4 h-4" />{/snippet}
                <div class="flex w-48 flex-col gap-2">{@render renderViewControls(true)}</div>
              </ToolbarMenu>
              <ToolbarMenu label={$t('printers.toolbar.actions', 'Actions')}>
                {#snippet icon()}<MoreHorizontal class="w-4 h-4" />{/snippet}
                <div class="flex w-48 flex-col gap-2">{@render renderActionControls(true)}</div>
              </ToolbarMenu>
            </div>{/if}
        </div>
      </div>{/if}

    {#if commandDeckControlsPrinterId == null && !isLoading && printers && printers.length > 0}<PrinterSlicerBindings
        {printers}
      />{/if}

    {#if isLoading}<div class="text-center py-12 text-bambu-gray">
        {$t('common.loading')}
      </div>{:else}{#if printers?.length === 0}<Card>
          <CardContent class="text-center py-12">
            <p class="text-bambu-gray mb-4">{$t('printers.noPrintersConfigured')}</p>
            <Button
              onclick={() => (showAddModal = true)}
              disabled={!hasPermission('printers:create')}
              title={!hasPermission('printers:create') ? $t('printers.permission.noAdd') : undefined}
            >
              <Plus class="w-4 h-4" />
              {$t('printers.addPrinter')}
            </Button>
          </CardContent>
        </Card>{:else}{#if commandDeckControlsPrinterId == null && sortedPrinters.length === 0 && (search.trim() || statusFilter !== 'all' || locationFilter !== 'all')}<Card>
            <CardContent class="text-center py-12">
              <p class="text-bambu-gray">{$t('printers.noSearchResults')}</p>
            </CardContent>
          </Card>{:else}{#if commandDeckControlsPrinterId == null && pageView === 'camwall'}<CameraWall
              printers={sortedPrinters.filter(
                (printer) => printer.capabilities?.camera ?? printer.provider !== 'moonraker',
              )}
              maxLive={camWallMaxLive}
              snapshotIntervalSec={camWallSnapshotSec}
              onTileClick={(id, name) => {
                const cameraMode = settings?.camera_view_mode || 'window';
                if (cameraMode === 'embedded') {
                  embeddedCameraPrinters = new Map(embeddedCameraPrinters).set(id, {
                    id,
                    name,
                  });
                } else {
                  const saved = localStorage.getItem('cameraWindowState');
                  const state = saved
                    ? JSON.parse(saved)
                    : {
                        width: 640,
                        height: 400,
                      };
                  const features = [
                    `width=${state.width}`,
                    `height=${state.height}`,
                    state.left !== undefined ? `left=${state.left}` : '',
                    state.top !== undefined ? `top=${state.top}` : '',
                    'menubar=no,toolbar=no,location=no,status=no',
                  ]
                    .filter(Boolean)
                    .join(',');
                  window.open(`/camera/${id}`, `camera-${id}`, features);
                }
              }}
              statusMode={camWallStatusMode}
              onChangeMaxLive={(next) => {
                camWallMaxLive = next;
                localStorage.setItem('camWallMaxLive', String(next));
              }}
              onChangeSnapshotIntervalSec={(next) => {
                camWallSnapshotSec = next;
                localStorage.setItem('camWallSnapshotSec', String(next));
              }}
              onChangeStatusMode={(next) => {
                camWallStatusMode = next;
                localStorage.setItem('camWallStatusMode', next);
              }}
            />{:else}{#if commandDeckControlsPrinterId == null && groupedPrinters}<div class="space-y-6">
                {#each (() => {
                  const keys = sortBy === 'status' ? STATUS_GROUP_ORDER.filter((k) => groupedPrinters[k]?.length > 0) : Object.keys(groupedPrinters);
                  return sortAsc ? keys : [...keys].reverse();
                })() as groupKey (groupKey)}
                  {@const groupPrinters = groupedPrinters[groupKey]}
                  {@const collapseKey = `${sortBy}:${groupKey}`}
                  {@const isOpen = !collapsedSections[collapseKey]}
                  {@const dot =
                    sortBy === 'status'
                      ? STATUS_GROUP_META[groupKey]?.dot || 'bg-bambu-green'
                      : 'bg-bambu-green'}
                  {@const label =
                    sortBy === 'status' ? $t(STATUS_GROUP_META[groupKey]?.labelKey || groupKey) : groupKey}
                  <Collapsible
                    open={isOpen}
                    onToggle={() => toggleSectionCollapse(collapseKey)}
                    summaryClassName="py-1"
                  >
                    {#snippet summary()}<h2 class="text-lg font-semibold text-white flex items-center gap-2">
                        <span class={`w-2 h-2 rounded-full ${dot}`}></span>
                        {label}
                        <span class="text-sm font-normal text-bambu-gray">({groupPrinters.length})</span>
                        {#if selectionMode}<button
                            onclick={(e) => {
                              e.stopPropagation();
                              if (sortBy === 'location')
                                selectByLocation(groupKey === 'Ungrouped' ? '' : groupKey);
                              else if (sortBy === 'status') selectByState(groupKey as PrinterState);
                              else if (sortBy === 'model') selectByModel(groupKey);
                            }}
                            class="text-xs text-bambu-green hover:text-bambu-green-light transition-colors ml-1"
                          >
                            {$t('printers.bulk.selectAll')}
                          </button>{/if}
                      </h2>{/snippet}
                    <div class={`grid gap-4 ${cardSize >= 3 ? 'gap-6' : ''} ${getGridClasses()}`}>
                      {#each groupPrinters as printer (printer.id)}
                        <PrinterCard
                          {printer}
                          hideIfDisconnected={hideDisconnected}
                          maintenanceInfo={maintenanceByPrinter[printer.id]}
                          {viewMode}
                          {cardSize}
                          amsThresholds={settings
                            ? {
                                humidityGood: Number(settings.ams_humidity_good) || 40,
                                humidityFair: Number(settings.ams_humidity_fair) || 60,
                                tempGood: Number(settings.ams_temp_good) || 28,
                                tempFair: Number(settings.ams_temp_fair) || 35,
                              }
                            : undefined}
                          {spoolmanEnabled}
                          {hasUnlinkedSpools}
                          {linkedSpools}
                          spoolmanUrl={spoolmanStatus?.url}
                          {spoolmanSyncMode}
                          onGetAssignment={getAssignment}
                          onUnassignSpool={(pid, aid, tid) =>
                            unassignMutation.mutate({
                              printerId: pid,
                              amsId: aid,
                              trayId: tid,
                            })}
                          {spoolmanSpools}
                          {spoolmanSlotAssignments}
                          spoolmanLoading={spoolmanSpoolsLoading || spoolmanAssignmentsLoading}
                          onUnassignSpoolmanSpool={(id) => unassignSpoolmanMutation.mutate(id)}
                          timeFormat={settings?.time_format || 'system'}
                          cameraViewMode={settings?.camera_view_mode || 'window'}
                          onOpenEmbeddedCamera={(id, name) =>
                            (embeddedCameraPrinters = new Map(embeddedCameraPrinters).set(id, {
                              id,
                              name,
                            }))}
                          checkPrinterFirmware={settings?.check_printer_firmware !== false}
                          dryingPresets={effectiveDryingPresets}
                          nozzleTempPresets={effectiveNozzleTempPresets}
                          bedTempPresets={effectiveBedTempPresets}
                          chamberTempPresets={effectiveChamberTempPresets}
                          fanSpeedPresets={effectiveFanSpeedPresets}
                          requirePlateClear={settings?.require_plate_clear === true}
                          {selectionMode}
                          isSelected={selectedPrinterIds.has(printer.id)}
                          onToggleSelect={toggleSelect}
                          onOpenCompactCard={openCompactCard}
                        />
                      {/each}
                    </div>
                  </Collapsible>
                {/each}
              </div>{:else}<div
                class={`grid gap-4 ${commandDeckControlsPrinterId != null ? 'mx-auto max-w-3xl' : `${cardSize >= 3 ? 'gap-6' : ''} ${getGridClasses()}`}`}
              >
                {#each commandDeckControlsPrinterId != null ? controlPrinters : sortedPrinters as printer (printer.id)}
                  <PrinterCard
                    {printer}
                    hideIfDisconnected={commandDeckControlsPrinterId == null && hideDisconnected}
                    maintenanceInfo={maintenanceByPrinter[printer.id]}
                    viewMode={commandDeckControlsPrinterId != null ? 'expanded' : viewMode}
                    cardSize={commandDeckControlsPrinterId != null ? 2 : cardSize}
                    {spoolmanEnabled}
                    {hasUnlinkedSpools}
                    {linkedSpools}
                    spoolmanUrl={spoolmanStatus?.url}
                    {spoolmanSyncMode}
                    onGetAssignment={getAssignment}
                    onUnassignSpool={(pid, aid, tid) =>
                      unassignMutation.mutate({
                        printerId: pid,
                        amsId: aid,
                        trayId: tid,
                      })}
                    {spoolmanSpools}
                    {spoolmanSlotAssignments}
                    spoolmanLoading={spoolmanSpoolsLoading || spoolmanAssignmentsLoading}
                    onUnassignSpoolmanSpool={(id) => unassignSpoolmanMutation.mutate(id)}
                    amsThresholds={settings
                      ? {
                          humidityGood: Number(settings.ams_humidity_good) || 40,
                          humidityFair: Number(settings.ams_humidity_fair) || 60,
                          tempGood: Number(settings.ams_temp_good) || 28,
                          tempFair: Number(settings.ams_temp_fair) || 35,
                        }
                      : undefined}
                    timeFormat={settings?.time_format || 'system'}
                    cameraViewMode={settings?.camera_view_mode || 'window'}
                    onOpenEmbeddedCamera={(id, name) =>
                      (embeddedCameraPrinters = new Map(embeddedCameraPrinters).set(id, {
                        id,
                        name,
                      }))}
                    checkPrinterFirmware={settings?.check_printer_firmware !== false}
                    dryingPresets={effectiveDryingPresets}
                    nozzleTempPresets={effectiveNozzleTempPresets}
                    bedTempPresets={effectiveBedTempPresets}
                    chamberTempPresets={effectiveChamberTempPresets}
                    fanSpeedPresets={effectiveFanSpeedPresets}
                    requirePlateClear={settings?.require_plate_clear === true}
                    selectionMode={commandDeckControlsPrinterId == null && selectionMode}
                    isSelected={selectedPrinterIds.has(printer.id)}
                    onToggleSelect={toggleSelect}
                    onOpenCompactCard={openCompactCard}
                  />
                {/each}
              </div>{/if}{/if}{/if}{/if}{/if}

    {#if commandDeckControlsPrinterId != null && controlPrinters.length > 0}<div
        class="mx-auto mt-6 max-w-3xl"
      >
        <PrinterSlicerBindings printers={controlPrinters} />
      </div>{/if}

    {#if commandDeckControlsPrinterId == null && cardSize === 2 && compactDrilldownPrinterId != null}<button
        type="button"
        onclick={returnToCompactCards}
        class={`fixed bottom-5 left-1/2 z-40 inline-flex -translate-x-1/2 items-center gap-2 rounded-full border px-4 py-2 text-sm font-medium shadow-xl transition-colors ${accentButtonClass}`}
        title={$t('common.back', 'Back')}
      >
        <ArrowLeft class="w-4 h-4" />
        {$t('common.back', 'Back')}
      </button>{/if}

    {#if showAddModal}<AddPrinterModal
        onClose={() => (showAddModal = false)}
        onAdd={(data) => addMutation.mutate(data)}
        existingSerials={printers?.flatMap((p) => (p.serial_number ? [p.serial_number] : [])) || []}
      />{/if}

    {#if commandDeckControlsPrinterId == null && selectionMode && printers}<BulkPrinterToolbar
        selectedIds={selectedPrinterIds}
        {printers}
        onClose={clearSelection}
        onSelectAll={selectAll}
        onSelectByLocation={selectByLocation}
        onSelectByState={selectByState}
        onAction={handleBulkAction}
        actionPending={bulkActionPending}
      />{/if}

    {#if bulkConfirmAction === 'stop'}<ConfirmModal
        title={$t('printers.bulk.confirm.stopTitle', {
          count: selectedPrinterIds.size,
        })}
        message={$t('printers.bulk.confirm.stopMessage', {
          count: selectedPrinterIds.size,
        })}
        confirmText={$t('printers.bulk.confirm.stopButton')}
        variant="danger"
        isLoading={bulkActionPending}
        onConfirm={() => executeBulkAction('stop')}
        onCancel={() => (bulkConfirmAction = null)}
      />{/if}
    {#if bulkConfirmAction === 'pause'}<ConfirmModal
        title={$t('printers.bulk.confirm.pauseTitle', {
          count: selectedPrinterIds.size,
        })}
        message={$t('printers.bulk.confirm.pauseMessage', {
          count: selectedPrinterIds.size,
        })}
        confirmText={$t('printers.bulk.confirm.pauseButton')}
        isLoading={bulkActionPending}
        onConfirm={() => executeBulkAction('pause')}
        onCancel={() => (bulkConfirmAction = null)}
      />{/if}
    {#if bulkConfirmAction === 'clearPlate'}<ConfirmModal
        title={$t('printers.bulk.confirm.clearPlateTitle', {
          count: selectedPrinterIds.size,
        })}
        message={$t('printers.bulk.confirm.clearPlateMessage', {
          count: selectedPrinterIds.size,
        })}
        confirmText={$t('printers.bulk.confirm.clearPlateButton')}
        isLoading={bulkActionPending}
        onConfirm={() => executeBulkAction('clearPlate')}
        onCancel={() => (bulkConfirmAction = null)}
      />{/if}

    {#each Array.from(embeddedCameraPrinters.values()) as camera, index (camera.id)}
      <EmbeddedCameraViewer
        printerId={camera.id}
        printerName={camera.name}
        viewerIndex={index}
        onClose={() =>
          (embeddedCameraPrinters = ((prev: typeof embeddedCameraPrinters) => {
            const next = new Map(prev);
            next.delete(camera.id);
            return next;
          })(embeddedCameraPrinters))}
      />
    {/each}
  </div>{/if}
