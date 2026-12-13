<script lang="ts">
  import {
    Trash2,
    Package,
    Search,
    Filter,
    Upload,
    ExternalLink,
    CheckSquare,
    X,
    Pencil,
    LayoutGrid,
    List,
    CalendarDays,
    ArrowUpDown,
    Star,
    Tag,
    AlertCircle,
    Copy,
    FileText,
    FileCode,
    FileSpreadsheet,
    GitCompare,
    Loader2,
    FolderKanban,
    ChevronLeft,
    ChevronRight,
    Settings,
    ClipboardList,
    Archive as ArchiveIcon,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t } from '../i18n';
  import { auth, hasPermission, hasAnyPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { queryClient, createQuery, createMutation } from './fleet/queries.svelte';
  import { currentMediaToken } from './fleet/live.svelte';
  import Button from '../Button.svelte';
  import Dialog from './archives/Dialog.svelte';
  import ConfirmModal from './archives/ConfirmModal.svelte';
  import ArchiveItem from './archives/ArchiveItem.svelte';
  import ArchivePaginationBar from './archives/ArchivePaginationBar.svelte';
  import CalendarView from './archives/CalendarView.svelte';
  import UploadModal from './archives/UploadModal.svelte';
  import BatchTagModal from './archives/BatchTagModal.svelte';
  import BatchProjectModal from './archives/BatchProjectModal.svelte';
  import PendingUploadsPanel from './archives/PendingUploadsPanel.svelte';
  import TagManagementModal from './archives/TagManagementModal.svelte';
  import CompareArchivesModal from './archives/CompareArchivesModal.svelte';
  import PurgeArchivesModal from './archives/PurgeArchivesModal.svelte';
  import { untrack } from 'svelte';
  import { queryKeys } from '../../api/queryKeys';
  import type { PrintLogEntry } from '../../api/client';
  import type { SlicerType } from '../../utils/slicer';
  import { formatDateTime, parseUTCDate, type TimeFormat, formatDuration } from '../../utils/date';
  import { getCurrencySymbol } from '../../utils/currency';
  import { supportsSlicerWorkbench } from '../../features/slicer-workbench/source';
  import { FAILURE_REASON_KEYS, isSlicedFile } from './archives/archive';

  type SortOption = 'date-desc' | 'date-asc' | 'name-asc' | 'name-desc' | 'size-desc' | 'size-asc';
  type ViewMode = 'grid' | 'list' | 'calendar' | 'log';
  type Collection =
    | 'all'
    | 'recent'
    | 'this-week'
    | 'this-month'
    | 'favorites'
    | 'not-printed'
    | 'printed'
    | 'failed'
    | 'duplicates';

  // status values that indicate a print attempt has finished (regardless of outcome).
  // `archived` is the only status that means "uploaded but never sent to a printer."
  const PRINTED_STATUSES = ['completed', 'failed', 'aborted', 'cancelled', 'stopped'] as const;

  const collections: { id: Collection; label: string }[] = [
    { id: 'all', label: 'All Archives' },
    { id: 'recent', label: 'Last 24 Hours' },
    { id: 'this-week', label: 'This Week' },
    { id: 'this-month', label: 'This Month' },
    { id: 'favorites', label: 'Favorites' },
    { id: 'not-printed', label: 'Not Printed' },
    { id: 'printed', label: 'Printed' },
    { id: 'failed', label: 'Failed Prints' },
    { id: 'duplicates', label: 'Duplicates' },
  ];

  function savedOption<T extends string>(key: string, values: readonly T[], fallback: T) {
    const saved = localStorage.getItem(key);
    return values.find((value) => value === saved) ?? fallback;
  }

  function savedNumber(key: string, fallback: number, allowAll = false) {
    const value = Number(localStorage.getItem(key));
    return Number.isSafeInteger(value) && (value > 0 || (allowAll && value === -1)) ? value : fallback;
  }

  function savedColors(): Set<string> {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem('archiveFilterColors') || '[]');
      if (Array.isArray(saved) && saved.every((color) => typeof color === 'string')) return new Set(saved);
    } catch {
      // Invalid saved filters are replaced by the empty selection below.
    }
    return new Set();
  }

  let searchInputRef = $state<HTMLInputElement>();
  let search = $state(new URL(location.href).searchParams.get('search') || '');
  let filterPrinter = $state<number | null>(savedNumber('archiveFilterPrinter', 0) || null);
  let filterMaterial = $state(localStorage.getItem('archiveFilterMaterial'));
  let filterColors = $state(savedColors());
  let colorFilterMode = $state(savedOption('archiveColorFilterMode', ['or', 'and'], 'or'));
  let filterFavorites = $state(localStorage.getItem('archiveFilterFavorites') === 'true');
  let hideFailed = $state(localStorage.getItem('archiveHideFailed') === 'true');
  let hideDuplicates = $state(localStorage.getItem('archiveHideDuplicates') === 'true');
  let filterTag = $state(localStorage.getItem('archiveFilterTag'));
  let filterFileType = $state(savedOption('archiveFilterFileType', ['all', 'gcode', 'source'], 'all'));
  let viewMode = $state(
    savedOption<ViewMode>('archiveViewMode', ['grid', 'list', 'calendar', 'log'], 'grid'),
  );
  let sortBy = $state(
    savedOption<SortOption>(
      'archiveSortBy',
      ['date-desc', 'date-asc', 'name-asc', 'name-desc', 'size-desc', 'size-asc'],
      'date-desc',
    ),
  );
  let collection = $state(
    savedOption<Collection>(
      'archiveCollection',
      collections.map((c) => c.id),
      'all',
    ),
  );
  let pageIndex = $state(0);
  let pageSize = $state(savedNumber('archivePageSize', 50, true));
  let logFilterUser = $state(localStorage.getItem('logFilterUser'));
  let logFilterStatus = $state(localStorage.getItem('logFilterStatus'));
  let logFilterDateFrom = $state(localStorage.getItem('logFilterDateFrom') || '');
  let logFilterDateTo = $state(localStorage.getItem('logFilterDateTo') || '');
  let logOffset = $state(savedNumber('logOffset', 0));
  let logPageSize = $state(savedNumber('logPageSize', 25));

  let showUpload = $state(false);
  let uploadFiles = $state<File[]>([]);
  let selectedIds = $state<Set<number>>(new Set());
  let no3MFWarningDismissed = $state(localStorage.getItem('archiveNo3MFWarningDismissed') === 'true');

  const no3MFWarningQuery = createQuery(() => ({
    queryKey: ['archives', 'no-3mf-warning'],
    queryFn: api.getNo3MFWarning,
    staleTime: 5 * 60 * 1000,
    enabled: !no3MFWarningDismissed,
  }));
  const no3MFWarning = $derived(no3MFWarningQuery.data);

  const dismissNo3MFWarning = () => {
    localStorage.setItem('archiveNo3MFWarningDismissed', 'true');
    no3MFWarningDismissed = true;
  };
  let isSelectionMode = $state(false);
  let showBulkDeleteConfirm = $state(false);
  let showBatchTag = $state(false);
  let showBatchProject = $state(false);
  let showExportMenu = $state(false);
  let isExporting = $state(false);
  let showCompareModal = $state(false);
  let showTagManagement = $state(false);
  let showPurgeModal = $state(false);
  let highlightedArchiveId = $state<number | null>(null);
  let pendingNavigationArchiveId = $state<number | null>(null);
  let showClearLogConfirm = $state(false);
  let pendingDeleteEntryId = $state<number | null>(null);
  let editingLogEntry = $state<PrintLogEntry | null>(null);
  let editingLogFailureReason = $state('');
  let editingLogStatus = $state('');

  const archivesQuery = createQuery(() => ({
    queryKey: ['archives', filterPrinter],
    queryFn: () => api.getArchives(filterPrinter || undefined),
  }));
  const archives = $derived(archivesQuery.data);
  const isLoading = $derived(archivesQuery.current.isLoading);

  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const printers = $derived(printersQuery.data);

  const projectsQuery = createQuery(() => ({
    queryKey: ['projects'],
    queryFn: () => api.getProjects(),
  }));
  const projects = $derived(projectsQuery.data);

  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const settings = $derived(settingsQuery.data);

  const usersQuery = createQuery(() => ({
    queryKey: ['users'],
    queryFn: api.getUsers,
    enabled: viewMode === 'log',
  }));
  const users = $derived(usersQuery.data);

  const printLogDataQuery = createQuery(() => ({
    queryKey: [
      'print-log',
      filterPrinter,
      logFilterUser,
      logFilterStatus,
      logFilterDateFrom,
      logFilterDateTo,
      search,
      logOffset,
      logPageSize,
    ],
    queryFn: () =>
      api.getPrintLog({
        search: search || undefined,
        printerId: filterPrinter || undefined,
        username: logFilterUser || undefined,
        status: logFilterStatus || undefined,
        dateFrom: logFilterDateFrom || undefined,
        dateTo: logFilterDateTo || undefined,
        limit: logPageSize,
        offset: logOffset,
      }),
    enabled: viewMode === 'log',
  }));
  const printLogData = $derived(printLogDataQuery.data);
  const isLogLoading = $derived(printLogDataQuery.current.isLoading);
  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');
  const preferredSlicer: SlicerType = $derived(
    settings?.open_in_slicer || settings?.preferred_slicer || 'bambu_studio',
  );
  const useSlicerApi = $derived(settings?.use_slicer_api ?? false);

  const slicerCapabilitiesQuery = createQuery(() => ({
    queryKey: ['slicer-capabilities'],
    queryFn: api.getSlicerCapabilities,
    enabled: useSlicerApi,
    retry: false,
  }));
  const slicerCapabilities = $derived(slicerCapabilitiesQuery.data);
  const useWorkbench = $derived(
    slicerCapabilities?.capabilities && supportsSlicerWorkbench(slicerCapabilities),
  );
  const currency = $derived(getCurrencySymbol(settings?.currency || 'USD'));
  const bulkDeleteMutation = createMutation({
    mutationFn: async (ids: number[]) => {
      for (const id of ids) await api.deleteArchive(id);
      return ids.length;
    },
    onSettled: refreshArchives,
    onSuccess: (count) => {
      selectedIds = new Set();
      showToast(`${count} archive${count !== 1 ? 's' : ''} deleted`);
    },
    onError: () => {
      showToast($t('archives.toast.failedDeleteArchives'), 'error');
    },
  });

  const clearLogMutation = createMutation({
    mutationFn: () => api.clearPrintLog(),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['print-log'] });
      logOffset = 0;
      showToast($t('archives.log.cleared', { count: data.deleted }));
    },
    onError: () => {
      showToast($t('archives.log.clearFailed'), 'error');
    },
  });

  const deleteLogEntryMutation = createMutation({
    mutationFn: (id: number) => api.deletePrintLogEntry(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['print-log'] });
      queryClient.invalidateQueries({ queryKey: queryKeys.archiveStats() });
      showToast($t('archives.log.entryDeleted'));
    },
    onError: () => {
      showToast($t('archives.log.entryDeleteFailed'), 'error');
    },
  });

  const updateLogEntryMutation = createMutation({
    mutationFn: ({ id, body }: { id: number; body: { failure_reason?: string | null; status?: string } }) =>
      api.updatePrintLogEntry(id, body),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['print-log'] });
      // Also invalidate /archives/stats — the Failure Analysis widget there
      // groups by PrintLogEntry.failure_reason, so a re-classification needs
      // to flow through (#1687 part 4).
      queryClient.invalidateQueries({ queryKey: queryKeys.archiveStats() });
      editingLogEntry = null;
      showToast($t('archives.log.entryUpdated'));
    },
    onError: () => {
      showToast($t('archives.log.entryUpdateFailed'), 'error');
    },
  });

  function refreshArchives() {
    void queryClient.invalidateQueries({ queryKey: ['archives'] });
  }

  async function toggleFavorites() {
    const ids = [...selectedIds];
    try {
      for (const id of ids) await api.toggleFavorite(id);
      showToast(`Toggled favorites for ${ids.length} archive${ids.length !== 1 ? 's' : ''}`);
    } catch {
      showToast($t('archives.toast.failedUpdateFavorites'), 'error');
    } finally {
      refreshArchives();
    }
  }

  async function exportArchives(format: 'csv' | 'xlsx') {
    showExportMenu = false;
    isExporting = true;
    try {
      const { blob, filename } = await api.exportArchives({
        format,
        printerId: filterPrinter || undefined,
        status: collection === 'failed' ? 'failed' : undefined,
        search: search || undefined,
      });
      const target = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = target;
      link.download = filename;
      link.click();
      URL.revokeObjectURL(target);
      showToast($t('archives.toast.exportDownloaded'));
    } catch {
      showToast($t('archives.toast.exportFailed'), 'error');
    } finally {
      isExporting = false;
    }
  }

  function persist(key: string, read: () => string | number | boolean | null) {
    $effect(() => {
      const value = read();
      if (value === null || value === '') localStorage.removeItem(key);
      else localStorage.setItem(key, String(value));
    });
  }

  persist('archiveFilterPrinter', () => filterPrinter);
  persist('archiveFilterMaterial', () => filterMaterial);
  persist('archiveFilterColors', () => JSON.stringify([...filterColors]));
  persist('archiveColorFilterMode', () => colorFilterMode);
  persist('archiveFilterFavorites', () => filterFavorites);
  persist('archiveHideFailed', () => hideFailed);
  persist('archiveHideDuplicates', () => hideDuplicates);
  persist('archiveFilterTag', () => filterTag);
  persist('archiveFilterFileType', () => filterFileType);
  persist('archivePageSize', () => String(pageSize));
  persist('archiveViewMode', () => viewMode);
  persist('archiveSortBy', () => sortBy);
  persist('archiveCollection', () => collection);
  persist('logFilterUser', () => logFilterUser);
  persist('logFilterStatus', () => logFilterStatus);
  persist('logFilterDateFrom', () => logFilterDateFrom);
  persist('logFilterDateTo', () => logFilterDateTo);
  persist('logOffset', () => logOffset);
  persist('logPageSize', () => logPageSize);

  $effect(() => {
    // Start at the first page when the search criteria change.
    void [
      search,
      filterPrinter,
      filterMaterial,
      filterColors,
      colorFilterMode,
      filterFavorites,
      hideFailed,
      hideDuplicates,
      filterTag,
      filterFileType,
      sortBy,
      collection,
    ];
    pageIndex = 0;
  });

  const printerMap = $derived(new Map(printers?.map((p) => [p.id, p.name]) || []));
  const uniqueMaterials = $derived(
    [...new Set(archives?.flatMap((a) => a.filament_type?.split(', ') || []).filter(Boolean) || [])].sort(),
  );
  const uniqueColors = $derived([
    ...new Set(archives?.flatMap((a) => a.filament_color?.split(',') || []).filter(Boolean) || []),
  ]);
  const uniqueTags = $derived(
    [
      ...new Set(
        archives?.flatMap((a) => a.tags?.split(',').map((t) => t.trim()) || []).filter(Boolean) || [],
      ),
    ].sort(),
  );
  const filteredArchives = $derived(
    archives
      ?.filter((a) => {
        const now = new Date();
        // Collection filter

        const archiveDate = parseUTCDate(a.created_at) || new Date(0);
        let matchesCollection = true;

        switch (collection) {
          case 'recent':
            matchesCollection = now.getTime() - archiveDate.getTime() < 24 * 60 * 60 * 1000;
            break;
          case 'this-week':
            matchesCollection = now.getTime() - archiveDate.getTime() < 7 * 24 * 60 * 60 * 1000;
            break;
          case 'this-month':
            matchesCollection =
              archiveDate.getMonth() === now.getMonth() && archiveDate.getFullYear() === now.getFullYear();
            break;
          case 'favorites':
            matchesCollection = a.is_favorite === true;
            break;
          case 'not-printed':
            matchesCollection = a.status === 'archived';
            break;
          case 'printed':
            matchesCollection = (PRINTED_STATUSES as readonly string[]).includes(a.status);
            break;
          case 'failed':
            matchesCollection = a.status === 'failed' || a.status === 'aborted';
            break;
          case 'duplicates':
            matchesCollection = a.duplicate_count > 0;
            break;
        }

        // Search filter
        const matchesSearch = (a.print_name || a.filename).toLowerCase().includes(search.toLowerCase());

        // Material filter
        const matchesMaterial = !filterMaterial || a.filament_type?.split(', ').includes(filterMaterial);

        // Color filter (AND: must have all selected colors, OR: must have any selected color)
        const archiveColors = a.filament_color?.split(',') || [];
        const matchesColor =
          filterColors.size === 0 ||
          (colorFilterMode === 'or'
            ? archiveColors.some((c) => filterColors.has(c))
            : [...filterColors].every((c) => archiveColors.includes(c)));

        // Favorites filter (only apply if not using favorites collection)
        const matchesFavorites = collection === 'favorites' || !filterFavorites || a.is_favorite;

        // Hide failed filter (don't apply when viewing failed collection)
        const matchesHideFailed =
          collection === 'failed' || !hideFailed || (a.status !== 'failed' && a.status !== 'aborted');

        // Hide duplicates filter (don't apply when viewing duplicates collection)
        const matchesHideDuplicates =
          collection === 'duplicates' ||
          !hideDuplicates ||
          a.duplicate_count === 0 ||
          a.duplicate_sequence === 0;

        // Tag filter
        const archiveTags = a.tags?.split(',').map((t) => t.trim()) || [];
        const matchesTag = !filterTag || archiveTags.includes(filterTag);

        // File type filter (gcode = sliced, source = project file only)
        const isGcodeFile = isSlicedFile(a);
        const matchesFileType =
          filterFileType === 'all' ||
          (filterFileType === 'gcode' && isGcodeFile) ||
          (filterFileType === 'source' && !isGcodeFile);

        return (
          matchesCollection &&
          matchesSearch &&
          matchesMaterial &&
          matchesColor &&
          matchesFavorites &&
          matchesHideFailed &&
          matchesHideDuplicates &&
          matchesTag &&
          matchesFileType
        );
      })
      .sort((a, b) => {
        switch (sortBy) {
          case 'date-desc':
            return (
              (parseUTCDate(b.created_at)?.getTime() || 0) - (parseUTCDate(a.created_at)?.getTime() || 0)
            );
          case 'date-asc':
            return (
              (parseUTCDate(a.created_at)?.getTime() || 0) - (parseUTCDate(b.created_at)?.getTime() || 0)
            );
          case 'name-asc':
            return (a.print_name || a.filename).localeCompare(b.print_name || b.filename);
          case 'name-desc':
            return (b.print_name || b.filename).localeCompare(a.print_name || a.filename);
          case 'size-desc':
            return b.file_size - a.file_size;
          case 'size-asc':
            return a.file_size - b.file_size;
          default:
            return 0;
        }
      }),
  );
  const totalFiltered = $derived(filteredArchives?.length || 0);
  const showAll = $derived(pageSize === -1);
  const effectivePageSize = $derived(showAll ? totalFiltered || 1 : pageSize);
  const totalPages = $derived(Math.max(1, Math.ceil(totalFiltered / effectivePageSize)));
  const paginatedArchives = $derived(
    showAll
      ? filteredArchives
      : filteredArchives?.slice(pageIndex * effectivePageSize, (pageIndex + 1) * effectivePageSize),
  );
  $effect(() => {
    if (pageIndex >= totalPages) pageIndex = totalPages - 1;
  });

  const handleNavigateToArchive = (archiveId: number) => {
    pendingNavigationArchiveId = archiveId;
    highlightedArchiveId = archiveId;
  };
  $effect(() => {
    if (highlightedArchiveId) {
      const id = highlightedArchiveId;
      untrack(() => {
        const index = filteredArchives?.findIndex((archive) => archive.id === id);
        if (index != null && index >= 0 && !showAll) pageIndex = Math.floor(index / effectivePageSize);
      });
      // Scroll to highlighted element after a short delay (to let the view render)
      const scrollTimer = setTimeout(() => {
        const element = document.querySelector(`[data-archive-id="${highlightedArchiveId}"]`);
        if (element) {
          element.scrollIntoView({ behavior: 'smooth', block: 'center' });
        } else if (pendingNavigationArchiveId === highlightedArchiveId) {
          showToast($t('archives.originalPrintNotVisible'), 'warning');
        }
        if (pendingNavigationArchiveId === highlightedArchiveId) {
          pendingNavigationArchiveId = null;
        }
      }, 100);

      // Clear highlight after 5 seconds
      const clearTimer = setTimeout(() => (highlightedArchiveId = null), 5000);
      return () => {
        clearTimeout(scrollTimer);
        clearTimeout(clearTimer);
      };
    }
  });
  const selectionMode = $derived(isSelectionMode || selectedIds.size > 0);

  const toggleSelect = (id: number) => {
    const next = new Set(selectedIds);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    selectedIds = next;
  };

  const selectAll = () => {
    if (filteredArchives) {
      selectedIds = new Set(filteredArchives.map((a) => a.id));
    }
  };

  const clearSelection = () => {
    selectedIds = new Set();
    isSelectionMode = false;
  };

  const toggleColor = (color: string) => {
    const next = new Set(filterColors);
    if (next.has(color)) {
      next.delete(color);
    } else {
      next.add(color);
    }
    filterColors = next;
  };

  const clearColorFilter = () => {
    filterColors = new Set();
  };

  const clearTopFilters = () => {
    search = '';
    filterPrinter = null;
    filterMaterial = null;
    filterFavorites = false;
    hideFailed = false;
    hideDuplicates = false;
    filterTag = null;
    filterFileType = 'all';
  };
  const hasTopFilters = $derived(
    search ||
      filterPrinter ||
      filterMaterial ||
      filterFavorites ||
      hideFailed ||
      hideDuplicates ||
      filterTag ||
      filterFileType !== 'all',
  );

  let isDraggingOver = $state(false);
  function dragOver(event: DragEvent) {
    if (showUpload || !event.dataTransfer?.types.includes('Files')) return;
    event.preventDefault();
    isDraggingOver = hasPermission('archives:create');
  }
  function drop(event: DragEvent) {
    isDraggingOver = false;
    if (showUpload || !event.dataTransfer?.files.length) return;
    event.preventDefault();
    if (!hasPermission('archives:create')) return;
    uploadFiles = [...event.dataTransfer.files].filter((file) => file.name.toLowerCase().endsWith('.3mf'));
    if (uploadFiles.length) showUpload = true;
    else showToast($t('archives.page.only3mfSupported'), 'warning');
  }

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') isDraggingOver = false;
    if (document.querySelector('dialog[open], [role="dialog"], [data-archive-context]')) return;
    const target = e.target;
    if (!(target instanceof HTMLElement)) return;
    // Ignore if typing in an input/textarea
    if (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable) {
      if (e.key === 'Escape') {
        target.blur();
      }
      return;
    }

    switch (e.key) {
      case '/':
        e.preventDefault();
        searchInputRef?.focus();
        break;
      case 'u':
      case 'U':
        if (!e.metaKey && !e.ctrlKey && hasPermission('archives:create')) {
          e.preventDefault();
          showUpload = true;
        }
        break;
      case 'Escape':
        if (selectionMode) {
          clearSelection();
        }
        break;
    }
  };

  $effect(() => {
    window.addEventListener('layercove:slice-finished', refreshArchives);
    return () => window.removeEventListener('layercove:slice-finished', refreshArchives);
  });
</script>

<svelte:window
  onkeydown={handleKeyDown}
  ondragover={dragOver}
  ondragenter={dragOver}
  ondragleave={(event) => {
    if (!event.relatedTarget) isDraggingOver = false;
  }}
  ondragend={() => (isDraggingOver = false)}
  ondrop={drop}
/>

<div class="p-4 md:p-8 relative">
  <!-- Drag & Drop Overlay -->
  {#if isDraggingOver}
    <div class="fixed inset-0 z-50 bg-bambu-dark/90 flex items-center justify-center pointer-events-none">
      <div class="border-4 border-dashed border-bambu-green rounded-xl p-12 text-center">
        <Upload class="w-16 h-16 mx-auto mb-4 text-bambu-green" />
        <p class="text-2xl font-semibold text-white mb-2">{$t('archives.page.dropFilesHere')}</p>
        <p class="text-bambu-gray">{$t('archives.releaseToUpload')}</p>
      </div>
    </div>
  {/if}
  <!-- Selection Toolbar -->
  {#if selectionMode}
    <div
      class="fixed bottom-20 md:bottom-6 left-4 right-4 md:left-1/2 md:right-auto md:-translate-x-1/2 z-40 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl px-4 py-3 flex flex-wrap md:flex-nowrap items-center gap-2 md:gap-4"
    >
      <Button variant="secondary" size="sm" onclick={clearSelection}>
        <X class="w-4 h-4" />
        Close
      </Button>
      <div class="w-px h-6 bg-bambu-dark-tertiary"></div>
      <span class="text-white font-medium">{selectedIds.size} selected</span>
      <div class="w-px h-6 bg-bambu-dark-tertiary"></div>
      <Button variant="secondary" size="sm" onclick={selectAll}>Select All</Button>
      <div class="w-px h-6 bg-bambu-dark-tertiary"></div>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => (showBatchTag = true)}
        disabled={!hasAnyPermission('archives:update_own', 'archives:update_all')}
        title={!hasAnyPermission('archives:update_own', 'archives:update_all')
          ? $t('archives.permission.noUpdateArchives')
          : undefined}
      >
        <Tag class="w-4 h-4" />
        Tags
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => (showBatchProject = true)}
        disabled={!hasAnyPermission('archives:update_own', 'archives:update_all')}
        title={!hasAnyPermission('archives:update_own', 'archives:update_all')
          ? $t('archives.permission.noUpdateArchives')
          : undefined}
      >
        <FolderKanban class="w-4 h-4" />
        Project
      </Button>
      <Button
        variant="secondary"
        size="sm"
        disabled={!hasAnyPermission('archives:update_own', 'archives:update_all')}
        title={!hasAnyPermission('archives:update_own', 'archives:update_all')
          ? $t('archives.permission.noUpdateArchives')
          : undefined}
        onclick={toggleFavorites}
      >
        <Star class="w-4 h-4" />
        Favorite
      </Button>
      <Button
        size="sm"
        class="bg-red-500 hover:bg-red-600"
        onclick={() => (showBulkDeleteConfirm = true)}
        disabled={!hasAnyPermission('archives:delete_own', 'archives:delete_all')}
        title={!hasAnyPermission('archives:delete_own', 'archives:delete_all')
          ? $t('archives.permission.noDelete')
          : undefined}
      >
        <Trash2 class="w-4 h-4" />
        Delete
      </Button>
    </div>
  {/if}
  {#if no3MFWarning?.has_fallback && !no3MFWarningDismissed}
    <div
      class="mb-6 rounded-lg border border-amber-300 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-4 py-3 flex items-start gap-3"
    >
      <AlertCircle class="w-5 h-5 text-amber-600 dark:text-amber-400 flex-shrink-0 mt-0.5" />
      <div class="flex-1 min-w-0">
        <div class="text-sm font-medium text-amber-900 dark:text-amber-200">
          {$t('archives.no3mfBanner.title')}
        </div>
        <div class="text-xs text-amber-800/90 dark:text-amber-200/80 mt-1">
          {$t('archives.no3mfBanner.body')}{' '}
          <a
            href="https://wiki.bambuddy.cool/getting-started/#step-4-enable-store-sent-files-on-external-storage"
            target="_blank"
            rel="noreferrer"
            class="underline hover:text-amber-900 dark:hover:text-amber-100 inline-flex items-center gap-1"
          >
            {$t('archives.no3mfBanner.docsLink')}
            <ExternalLink class="w-3 h-3" />
          </a>
        </div>
      </div>
      <button
        onclick={dismissNo3MFWarning}
        class="text-amber-800/70 dark:text-amber-200/60 hover:text-amber-900 dark:hover:text-amber-200 flex-shrink-0 p-1 -m-1"
        title={$t('archives.no3mfBanner.dismissLabel')}
        aria-label={$t('archives.no3mfBanner.dismissLabel')}
      >
        <X class="w-4 h-4" />
      </button>
    </div>
  {/if}
  <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 mb-8">
    <div>
      <div class="flex items-start gap-3">
        <div>
          <h1 class="text-2xl font-bold text-white flex items-center gap-3">
            <ArchiveIcon class="w-7 h-7 text-bambu-green" />
            {$t('nav.archives')}
          </h1>
          <p class="text-bambu-gray mt-1">
            {`${totalFiltered} ${$t('archives.pagination.of')} ${archives?.length || 0} ${viewMode === 'log' ? $t('nav.archives').toLocaleLowerCase() : $t('archives.prints')}`}
          </p>
        </div>
        <select
          class="mt-0.5 px-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray-light text-sm focus:border-bambu-green focus:outline-none"
          aria-label="Archive period"
          value={collection}
          onchange={(e) => (collection = e.currentTarget.value as Collection)}
        >
          {#each collections as c (c.id)}
            <option value={c.id}>{c.label}</option>
          {/each}
        </select>
      </div>
    </div>
    <div class="flex items-center gap-2 sm:gap-3 flex-wrap">
      <!-- Export dropdown -->
      <div class="relative">
        <Button variant="secondary" onclick={() => (showExportMenu = !showExportMenu)} disabled={isExporting}>
          {#if isExporting}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <FileSpreadsheet class="w-4 h-4" />
          {/if}
          Export
        </Button>
        {#if showExportMenu}
          <div
            class="absolute right-0 top-full mt-1 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-20"
          >
            <button
              class="w-full px-4 py-2 text-left text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center gap-2 rounded-t-lg"
              onclick={() => exportArchives('csv')}
            >
              <FileText class="w-4 h-4" />
              Export as CSV
            </button>
            <button
              class="w-full px-4 py-2 text-left text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center gap-2 rounded-b-lg"
              onclick={() => exportArchives('xlsx')}
            >
              <FileSpreadsheet class="w-4 h-4" />
              Export as Excel
            </button>
          </div>
        {/if}
      </div>
      <!-- Compare button (only when 2-5 items selected) -->
      {#if selectedIds.size >= 2 && selectedIds.size <= 5}
        <Button variant="secondary" onclick={() => (showCompareModal = true)}>
          <GitCompare class="w-4 h-4" />
          Compare ({selectedIds.size})
        </Button>
      {/if}
      {#if !selectionMode}
        <Button variant="secondary" onclick={() => (isSelectionMode = true)}>
          <CheckSquare class="w-4 h-4" />
          Select
        </Button>
      {/if}
      <Button
        onclick={() => (showUpload = true)}
        disabled={!hasPermission('archives:create')}
        title={!hasPermission('archives:create') ? $t('archives.permission.noCreate') : undefined}
      >
        <Upload class="w-4 h-4" />
        Upload 3MF
      </Button>
      {#if hasPermission('archives:purge')}
        <Button
          variant="secondary"
          onclick={() => (showPurgeModal = true)}
          title={$t('archivePurge.headerTooltip')}
        >
          <Trash2 class="w-4 h-4 mr-2" />
          {$t('archivePurge.headerButton')}
        </Button>
      {/if}
    </div>
  </div>
  <!-- View mode toggle — always visible -->
  <div
    class="flex items-center border border-bambu-dark-tertiary rounded-lg overflow-hidden flex-shrink-0 w-fit mb-4"
  >
    <button
      class={`p-2 ${viewMode === 'grid' ? 'bg-bambu-green text-white' : 'bg-bambu-dark text-bambu-gray hover:text-white'}`}
      onclick={() => (viewMode = 'grid')}
      title={$t('archives.gridView')}
    >
      <LayoutGrid class="w-4 h-4" />
    </button>
    <button
      class={`p-2 ${viewMode === 'list' ? 'bg-bambu-green text-white' : 'bg-bambu-dark text-bambu-gray hover:text-white'}`}
      onclick={() => (viewMode = 'list')}
      title={$t('archives.listView')}
    >
      <List class="w-4 h-4" />
    </button>
    <button
      class={`p-2 ${viewMode === 'calendar' ? 'bg-bambu-green text-white' : 'bg-bambu-dark text-bambu-gray hover:text-white'}`}
      onclick={() => (viewMode = 'calendar')}
      title={$t('archives.calendarView')}
    >
      <CalendarDays class="w-4 h-4" />
    </button>
    <button
      class={`p-2 ${viewMode === 'log' ? 'bg-bambu-green text-white' : 'bg-bambu-dark text-bambu-gray hover:text-white'}`}
      onclick={() => (viewMode = 'log')}
      title={$t('archives.logView')}
    >
      <ClipboardList class="w-4 h-4" />
    </button>
  </div>
  <!-- Filters (hidden in log view which has its own filters) -->
  {#if viewMode !== 'log'}
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow mb-6">
      <div class="p-6 py-4">
        <div class="flex flex-col md:flex-row gap-3 md:gap-4 md:items-center md:flex-wrap">
          <!-- Search - full width on mobile -->
          <div class="w-full md:flex-1 relative md:min-w-[200px]">
            <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              bind:this={searchInputRef}
              type="text"
              placeholder={$t('archives.searchPlaceholder')}
              class="w-full pl-10 pr-4 py-3 md:py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={search}
              oninput={(e) => (search = e.currentTarget.value)}
            />
          </div>
          <!-- Filters - horizontal scroll on mobile -->
          <div
            class="flex gap-2 md:gap-4 overflow-x-auto pb-1 md:pb-0 -mx-4 px-4 md:mx-0 md:px-0 md:flex-wrap scrollbar-hide"
          >
            <div class="flex items-center gap-2 flex-shrink-0">
              <Filter class="w-4 h-4 text-bambu-gray hidden md:block" />
              <select
                class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                aria-label={$t('archives.log.printer')}
                value={filterPrinter || ''}
                onchange={(e) =>
                  (filterPrinter = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
              >
                <option value="">All Printers</option>
                {#each printers as p (p.id)}
                  <option value={p.id}>{p.name}</option>
                {/each}
              </select>
            </div>
            <div class="flex items-center gap-2 flex-shrink-0">
              <Package class="w-4 h-4 text-bambu-gray hidden md:block" />
              <select
                class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                aria-label={$t('inventory.material')}
                value={filterMaterial || ''}
                onchange={(e) => (filterMaterial = e.currentTarget.value || null)}
              >
                <option value="">All Materials</option>
                {#each uniqueMaterials as m (m)}
                  <option value={m}>{m}</option>
                {/each}
              </select>
            </div>
            <div class="flex items-center gap-2 flex-shrink-0">
              <FileCode class="w-4 h-4 text-bambu-gray hidden md:block" />
              <select
                class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                aria-label="File type"
                value={filterFileType}
                onchange={(e) => (filterFileType = e.currentTarget.value as 'all' | 'gcode' | 'source')}
              >
                <option value="all">All Files</option>
                <option value="gcode">Sliced (GCODE)</option>
                <option value="source">Source Only</option>
              </select>
            </div>
            <button
              onclick={() => (filterFavorites = !filterFavorites)}
              class={`flex items-center gap-2 px-3 py-2 rounded-lg border transition-colors flex-shrink-0 ${
                filterFavorites
                  ? 'bg-yellow-100 dark:bg-yellow-500/20 border-yellow-500 text-yellow-700 dark:text-yellow-400'
                  : 'bg-bambu-dark border-bambu-dark-tertiary text-bambu-gray hover:text-white'
              }`}
              title={filterFavorites ? $t('archives.showAll') : $t('archives.showFavoritesOnly')}
            >
              <Star class={`w-4 h-4 ${filterFavorites ? 'fill-yellow-400' : ''}`} />
              <span class="text-sm hidden md:inline">Favorites</span>
            </button>
            <button
              onclick={() => (hideFailed = !hideFailed)}
              class={`flex items-center gap-2 px-3 py-2 rounded-lg border transition-colors flex-shrink-0 ${
                hideFailed
                  ? 'bg-red-100 dark:bg-red-500/20 border-red-500 text-red-700 dark:text-red-400'
                  : 'bg-bambu-dark border-bambu-dark-tertiary text-bambu-gray hover:text-white'
              }`}
              title={hideFailed ? $t('archives.showFailedPrints') : $t('archives.hideFailedPrints')}
            >
              <AlertCircle class={`w-4 h-4 ${hideFailed ? '' : ''}`} />
              <span class="text-sm hidden md:inline">Hide Failed</span>
            </button>
            <button
              onclick={() => (hideDuplicates = !hideDuplicates)}
              class={`flex items-center gap-2 px-3 py-2 rounded-lg border transition-colors flex-shrink-0 ${
                hideDuplicates
                  ? 'bg-purple-100 dark:bg-purple-500/20 border-purple-500 text-purple-700 dark:text-purple-400'
                  : 'bg-bambu-dark border-bambu-dark-tertiary text-bambu-gray hover:text-white'
              }`}
              title={$t('archives.hideDuplicates')}
            >
              <Copy class="w-4 h-4" />
              <span class="text-sm hidden md:inline">{$t('archives.hideDuplicates')}</span>
            </button>
            {#if uniqueTags.length > 0}
              <div class="flex items-center gap-2 flex-shrink-0">
                <Tag class="w-4 h-4 text-bambu-gray hidden md:block" />
                <select
                  class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                  value={filterTag || ''}
                  onchange={(e) => (filterTag = e.currentTarget.value || null)}
                >
                  <option value="">All Tags</option>
                  {#each uniqueTags as tag (tag)}
                    <option value={tag}>{tag}</option>
                  {/each}
                </select>
                <button
                  onclick={() => (showTagManagement = true)}
                  class="p-2 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-green transition-colors"
                  title={$t('archives.manageTags')}
                >
                  <Settings class="w-4 h-4" />
                </button>
              </div>
            {/if}
            <div class="flex items-center gap-2 flex-shrink-0">
              <ArrowUpDown class="w-4 h-4 text-bambu-gray hidden md:block" />
              <select
                class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                aria-label={$t('archives.sortBy')}
                value={sortBy}
                onchange={(e) => (sortBy = e.currentTarget.value as SortOption)}
              >
                <option value="date-desc">{$t('archives.sortNewest')}</option>
                <option value="date-asc">{$t('archives.sortOldest')}</option>
                <option value="name-asc">{$t('archives.sortName')} A-Z</option>
                <option value="name-desc">{$t('archives.sortName')} Z-A</option>
                <option value="size-desc">{$t('archives.sortLargest')}</option>
                <option value="size-asc">{$t('archives.sortSmallest')}</option>
              </select>
            </div>
          </div>
          {#if hasTopFilters}
            <Button
              variant="ghost"
              size="sm"
              onclick={clearTopFilters}
              class="text-bambu-gray hover:text-white"
            >
              <X class="w-4 h-4" />
              Reset
            </Button>
          {/if}
        </div>
        <!-- Color Filter -->
        {#if uniqueColors.length > 0}
          <div class="flex items-center gap-3 mt-4 pt-4 border-t border-bambu-dark-tertiary">
            <span class="text-xs text-bambu-gray">Colors:</span>
            {#if filterColors.size > 1}
              <button
                onclick={() => (colorFilterMode = colorFilterMode === 'or' ? 'and' : 'or')}
                class={`px-2 py-0.5 text-xs rounded transition-colors ${
                  colorFilterMode === 'and'
                    ? 'bg-bambu-green text-white'
                    : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white'
                }`}
                title={colorFilterMode === 'or' ? 'Match ANY selected color' : 'Match ALL selected colors'}
              >
                {colorFilterMode.toUpperCase()}
              </button>
            {/if}
            <div class="flex items-center gap-1.5 flex-wrap">
              {#each uniqueColors as color (color)}
                <button
                  onclick={() => toggleColor(color)}
                  class={`w-6 h-6 rounded-full border-2 transition-all ${
                    filterColors.has(color)
                      ? 'border-bambu-green scale-110'
                      : 'border-white/20 hover:border-white/40'
                  }`}
                  style:background-color={color}
                  title={color}
                ></button>
              {/each}
            </div>
            {#if filterColors.size > 0}
              <button
                onclick={clearColorFilter}
                class="text-xs text-bambu-gray hover:text-white flex items-center gap-1"
              >
                <X class="w-3 h-3" />
                Clear
              </button>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  {/if}
  <!-- Pending Uploads Panel (visible when in queue mode with pending files) -->
  <PendingUploadsPanel />
  <!-- Archives -->
  {#if archivesQuery.current.error && viewMode !== 'log'}
    <p role="alert">{archivesQuery.current.error.message}</p>
    <Button onclick={refreshArchives}>{$t('common.retry')}</Button>
  {:else if isLoading && viewMode !== 'log'}
    <div class="text-center py-12 text-bambu-gray">{$t('archives.loadingArchives')}</div>
  {:else}
    {#if filteredArchives?.length === 0 && viewMode !== 'log' && viewMode !== 'calendar'}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="p-6 text-center py-12">
          <p class="text-bambu-gray">
            {search ? $t('archives.noArchivesSearch') : $t('archives.noArchivesYet')}
          </p>
          <p class="text-sm text-bambu-gray mt-2">Archives are created automatically when prints complete</p>
        </div>
      </div>
    {:else}
      {#if viewMode === 'calendar'}
        <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow p-6">
          <CalendarView
            archives={filteredArchives || []}
            onArchiveClick={(archive) => {
              // Switch to grid view and highlight the archive
              search = ''; // Clear search to show all archives
              viewMode = 'grid';
              highlightedArchiveId = archive.id;
            }}
            {highlightedArchiveId}
          />
        </div>
      {:else}
        {#if viewMode === 'grid'}
          <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-6">
            {#each paginatedArchives as archive (archive.id)}
              <ArchiveItem
                {archive}
                printerName={archive.printer_id
                  ? printerMap.get(archive.printer_id) || 'Unknown'
                  : archive.sliced_for_model || 'No Printer'}
                isSelected={selectedIds.has(archive.id)}
                onSelect={toggleSelect}
                {selectionMode}
                {projects}
                isHighlighted={archive.id === highlightedArchiveId}
                {timeFormat}
                {preferredSlicer}
                {useSlicerApi}
                {useWorkbench}
                {currency}
                onNavigateToArchive={handleNavigateToArchive}
              />
            {/each}
          </div>
          <ArchivePaginationBar
            {pageIndex}
            {pageSize}
            totalRows={totalFiltered}
            {totalPages}
            onPageChange={(next) => (pageIndex = next)}
            onPageSizeChange={(size) => {
              pageSize = size;
              pageIndex = 0;
            }}
          />
        {:else}
          {#if viewMode === 'list'}
            <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
              <div class="divide-y divide-bambu-dark-tertiary">
                <!-- List Header -->
                <div class="hidden md:grid grid-cols-12 gap-4 px-4 py-3 text-xs text-bambu-gray font-medium">
                  <div class="col-span-1"></div>
                  <div class="col-span-4">Name</div>
                  <div class="col-span-2">Printer</div>
                  <div class="col-span-2">Date</div>
                  <div class="col-span-1">Size</div>
                  <div class="col-span-2 text-right">Actions</div>
                </div>
                <!-- List Items -->
                {#each paginatedArchives as archive (archive.id)}
                  <ArchiveItem
                    list
                    {currency}
                    {timeFormat}
                    {archive}
                    printerName={archive.printer_id
                      ? printerMap.get(archive.printer_id) || 'Unknown'
                      : archive.sliced_for_model || 'No Printer'}
                    isSelected={selectedIds.has(archive.id)}
                    onSelect={toggleSelect}
                    {selectionMode}
                    {projects}
                    isHighlighted={archive.id === highlightedArchiveId}
                    {preferredSlicer}
                    {useSlicerApi}
                    {useWorkbench}
                    onNavigateToArchive={handleNavigateToArchive}
                  />
                {/each}
              </div>
            </div>
            <ArchivePaginationBar
              {pageIndex}
              {pageSize}
              totalRows={totalFiltered}
              {totalPages}
              onPageChange={(next) => (pageIndex = next)}
              onPageSizeChange={(size) => {
                pageSize = size;
                pageIndex = 0;
              }}
            />
          {:else}
            {#if viewMode === 'log'}
              <div class="space-y-4">
                <!-- Log filters -->
                <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
                  <div class="p-6 py-3">
                    <div class="flex flex-col md:flex-row gap-3 md:items-center md:flex-wrap">
                      <!-- Search -->
                      <div class="flex-1 relative md:min-w-[200px]">
                        <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
                        <input
                          type="text"
                          placeholder={$t('archives.searchPlaceholder')}
                          class="w-full pl-10 pr-4 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                          value={search}
                          oninput={(e) => {
                            search = e.currentTarget.value;
                            logOffset = 0;
                          }}
                        />
                      </div>
                      <!-- Printer filter -->
                      <select
                        class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                        aria-label={$t('archives.log.printer')}
                        value={filterPrinter || ''}
                        onchange={(e) => {
                          filterPrinter = e.currentTarget.value ? Number(e.currentTarget.value) : null;
                          logOffset = 0;
                        }}
                      >
                        <option value="">{$t('archives.log.allPrinters')}</option>
                        {#each printers as p (p.id)}
                          <option value={p.id}>{p.name}</option>
                        {/each}
                      </select>
                      <!-- User filter -->
                      <select
                        class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                        aria-label={$t('archives.log.user')}
                        value={logFilterUser || ''}
                        onchange={(e) => {
                          logFilterUser = e.currentTarget.value || null;
                          logOffset = 0;
                        }}
                      >
                        <option value="">{$t('archives.log.allUsers')}</option>
                        {#each users as u (u.id)}
                          <option value={u.username}>{u.username}</option>
                        {/each}
                      </select>
                      <!-- Status filter -->
                      <select
                        class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                        aria-label={$t('archives.log.status')}
                        value={logFilterStatus || ''}
                        onchange={(e) => {
                          logFilterStatus = e.currentTarget.value || null;
                          logOffset = 0;
                        }}
                      >
                        <option value="">{$t('archives.log.allStatuses')}</option>
                        <option value="completed">{$t('archives.status.completed')}</option>
                        <option value="failed">{$t('archives.status.failed')}</option>
                        <option value="stopped">{$t('archives.status.stopped')}</option>
                        <option value="cancelled">{$t('archives.log.cancelled')}</option>
                        <option value="skipped">{$t('archives.log.skipped')}</option>
                      </select>
                      <!-- Date range -->
                      <div class="flex items-center gap-2">
                        <label for="archive-log-from" class="text-sm text-bambu-gray">
                          {$t('archives.log.dateFrom')}
                        </label>
                        <input
                          type="date"
                          class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                          id="archive-log-from"
                          value={logFilterDateFrom}
                          oninput={(e) => {
                            logFilterDateFrom = e.currentTarget.value;
                            logOffset = 0;
                          }}
                        />
                      </div>
                      <div class="flex items-center gap-2">
                        <label for="archive-log-to" class="text-sm text-bambu-gray">
                          {$t('archives.log.dateTo')}
                        </label>
                        <input
                          type="date"
                          class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                          id="archive-log-to"
                          value={logFilterDateTo}
                          oninput={(e) => {
                            logFilterDateTo = e.currentTarget.value;
                            logOffset = 0;
                          }}
                        />
                      </div>
                      <!-- Clear log button -->
                      <div class="ml-auto">
                        <Button
                          variant="danger"
                          size="sm"
                          onclick={() => (showClearLogConfirm = true)}
                          disabled={!hasPermission('archives:delete_all') || clearLogMutation.isPending}
                        >
                          <Trash2 class="w-4 h-4" />
                          {$t('archives.log.clearLog')}
                        </Button>
                      </div>
                    </div>
                  </div>
                </div>
                <!-- Log table -->
                <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
                  {#if isLogLoading}
                    <div class="flex items-center justify-center py-12">
                      <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
                    </div>
                  {:else}
                    {#if !printLogData?.items.length}
                      <div class="text-center py-12 text-bambu-gray">{$t('archives.log.noEntries')}</div>
                    {:else}
                      <div class="overflow-x-auto">
                        <table class="w-full text-sm">
                          <thead>
                            <tr class="border-b border-bambu-dark-tertiary text-bambu-gray text-left">
                              <th class="px-4 py-3 font-medium">{$t('archives.log.date')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.printName')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.printer')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.user')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.status')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.duration')}</th>
                              <th class="px-4 py-3 font-medium">{$t('archives.log.filament')}</th>
                              <th class="px-4 py-3 font-medium w-10" aria-label={$t('common.actions')}></th>
                            </tr>
                          </thead>
                          <tbody class="divide-y divide-bambu-dark-tertiary">
                            {#each printLogData.items as entry (entry.id)}
                              <tr class="hover:bg-bambu-dark-secondary/50">
                                <td class="px-4 py-3 text-white whitespace-nowrap">
                                  {formatDateTime(entry.started_at || entry.created_at, timeFormat)}
                                </td>
                                <td class="px-4 py-3">
                                  <div class="flex items-center gap-2">
                                    {#if entry.thumbnail_path}
                                      {#if !auth.loading && (!auth.authEnabled || currentMediaToken())}
                                        <img
                                          src={api.getPrintLogThumbnail(entry.id)}
                                          alt=""
                                          class="w-8 h-8 rounded object-cover flex-shrink-0"
                                          onerror={(event) => event.currentTarget.setAttribute('hidden', '')}
                                          onload={(event) => event.currentTarget.removeAttribute('hidden')}
                                        />
                                      {/if}
                                    {/if}
                                    <span class="text-white break-words" title={entry.print_name || ''}>
                                      {entry.print_name || '—'}
                                    </span>
                                  </div>
                                </td>
                                <td class="px-4 py-3 text-bambu-gray-light">{entry.printer_name || '—'}</td>
                                <td class="px-4 py-3 text-bambu-gray-light">
                                  {entry.created_by_username || '—'}
                                </td>
                                <td class="px-4 py-3">
                                  <span
                                    class={`inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium ${
                                      entry.status === 'completed'
                                        ? 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400'
                                        : entry.status === 'failed'
                                          ? 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'
                                          : entry.status === 'stopped'
                                            ? 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400'
                                            : entry.status === 'cancelled'
                                              ? 'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400'
                                              : entry.status === 'skipped'
                                                ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400'
                                                : 'bg-gray-500/20 text-gray-400'
                                    }`}
                                  >
                                    {entry.status}
                                  </span>
                                  {#if entry.failure_reason}
                                    <span class="block text-[10px] text-bambu-gray mt-0.5">
                                      {$t(`editArchive.failureReasons.${entry.failure_reason}`, {
                                        defaultValue: entry.failure_reason,
                                      })}
                                    </span>
                                  {/if}
                                </td>
                                <td class="px-4 py-3 text-bambu-gray-light whitespace-nowrap">
                                  {entry.duration_seconds ? formatDuration(entry.duration_seconds) : '—'}
                                </td>
                                <td class="px-4 py-3">
                                  <div class="flex items-center gap-1.5">
                                    {#if entry.filament_color}
                                      <div class="flex items-center gap-0.5 flex-wrap">
                                        {#each entry.filament_color.split(',') as color}
                                          {@const trimmed = color.trim()}
                                          <span
                                            class="w-3 h-3 rounded-full border border-black/20 flex-shrink-0"
                                            style:background-color={trimmed.startsWith('#')
                                              ? trimmed
                                              : undefined}
                                            title={trimmed}
                                          ></span>
                                        {/each}
                                      </div>
                                    {/if}
                                    <span class="text-bambu-gray-light text-xs">
                                      {entry.filament_type || '—'}
                                    </span>
                                  </div>
                                </td>
                                <td class="px-4 py-3 text-right">
                                  <div class="inline-flex items-center gap-2">
                                    <button
                                      type="button"
                                      onclick={() => {
                                        editingLogEntry = entry;
                                        editingLogFailureReason = entry.failure_reason || '';
                                        editingLogStatus = entry.status;
                                      }}
                                      disabled={updateLogEntryMutation.isPending ||
                                        !(
                                          hasPermission('archives:update_all') ||
                                          hasPermission('archives:update_own')
                                        )}
                                      title={hasPermission('archives:update_all') ||
                                      hasPermission('archives:update_own')
                                        ? $t('archives.log.editEntryTitle')
                                        : $t('archives.permission.noEdit')}
                                      class="text-bambu-gray hover:text-bambu-blue disabled:opacity-40 disabled:hover:text-bambu-gray transition-colors"
                                    >
                                      <Pencil class="w-4 h-4" />
                                    </button>
                                    <button
                                      type="button"
                                      onclick={() => (pendingDeleteEntryId = entry.id)}
                                      disabled={deleteLogEntryMutation.isPending ||
                                        !(
                                          hasPermission('archives:delete_all') ||
                                          hasPermission('archives:delete_own')
                                        )}
                                      title={hasPermission('archives:delete_all') ||
                                      hasPermission('archives:delete_own')
                                        ? $t('archives.log.deleteEntryTitle')
                                        : $t('archives.permission.noDelete')}
                                      class="text-bambu-gray hover:text-red-600 dark:hover:text-red-400 disabled:opacity-40 disabled:hover:text-bambu-gray transition-colors"
                                    >
                                      <Trash2 class="w-4 h-4" />
                                    </button>
                                  </div>
                                </td>
                              </tr>
                            {/each}
                          </tbody>
                        </table>
                      </div>
                      <!-- Pagination -->
                      <div
                        class="flex items-center justify-between px-4 py-3 border-t border-bambu-dark-tertiary flex-wrap gap-2"
                      >
                        <div class="flex items-center gap-3">
                          <span class="text-sm text-bambu-gray">
                            {$t('archives.log.showing', {
                              count: Math.min(logOffset + logPageSize, printLogData.total),
                              total: printLogData.total,
                            })}
                          </span>
                          <div class="flex items-center gap-1.5">
                            <label for="archive-log-rows" class="text-xs text-bambu-gray">
                              {$t('archives.log.rowsPerPage')}
                            </label>
                            <select
                              class="px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-xs focus:border-bambu-green focus:outline-none"
                              id="archive-log-rows"
                              value={logPageSize}
                              onchange={(e) => {
                                logPageSize = Number(e.currentTarget.value);
                                logOffset = 0;
                              }}
                            >
                              <option value={10}>10</option>
                              <option value={25}>25</option>
                              <option value={50}>50</option>
                              <option value={100}>100</option>
                            </select>
                          </div>
                        </div>
                        <div class="flex items-center gap-2">
                          <span class="text-sm text-bambu-gray">
                            {$t('archives.log.page')}
                            {Math.floor(logOffset / logPageSize) + 1} / {Math.max(
                              1,
                              Math.ceil(printLogData.total / logPageSize),
                            )}
                          </span>
                          <Button
                            variant="secondary"
                            size="sm"
                            onclick={() => (logOffset = Math.max(0, logOffset - logPageSize))}
                            disabled={logOffset === 0}
                          >
                            <ChevronLeft class="w-4 h-4" />
                          </Button>
                          <Button
                            variant="secondary"
                            size="sm"
                            onclick={() => (logOffset = logOffset + logPageSize)}
                            disabled={logOffset + logPageSize >= printLogData.total}
                          >
                            <ChevronRight class="w-4 h-4" />
                          </Button>
                        </div>
                      </div>
                    {/if}
                  {/if}
                </div>
              </div>
            {/if}
          {/if}
        {/if}
      {/if}
    {/if}
  {/if}
  <!-- Upload Modal -->
  {#if showUpload}
    <UploadModal
      onClose={() => {
        showUpload = false;
        uploadFiles = [];
      }}
      initialFiles={uploadFiles}
    />
  {/if}
  <!-- Archive bulk-purge modal (#1008 follow-up) -->
  {#if showPurgeModal}
    <PurgeArchivesModal onClose={() => (showPurgeModal = false)} />
  {/if}
  <!-- Bulk Delete Confirmation -->
  {#if showBulkDeleteConfirm}
    <ConfirmModal
      title={$t('archives.modal.deleteArchives')}
      message={$t('archives.modal.deleteArchivesConfirm', { count: selectedIds.size })}
      confirmText={$t('archives.modal.deleteCount', { count: selectedIds.size })}
      variant="danger"
      onConfirm={() => {
        bulkDeleteMutation.mutate(Array.from(selectedIds));
        showBulkDeleteConfirm = false;
      }}
      onCancel={() => (showBulkDeleteConfirm = false)}
    />
  {/if}
  <!-- Batch Tag Modal -->
  {#if showBatchTag}
    <BatchTagModal
      selectedIds={Array.from(selectedIds)}
      existingTags={uniqueTags}
      onClose={() => (showBatchTag = false)}
    />
  {/if}
  <!-- Batch Project Modal -->
  {#if showBatchProject}
    <BatchProjectModal selectedIds={Array.from(selectedIds)} onClose={() => (showBatchProject = false)} />
  {/if}
  <!-- Compare Archives Modal -->
  {#if showCompareModal && selectedIds.size >= 2 && selectedIds.size <= 5}
    <CompareArchivesModal
      archiveIds={Array.from(selectedIds)}
      onClose={() => {
        showCompareModal = false;
        selectedIds = new Set();
        isSelectionMode = false;
      }}
    />
  {/if}
  <!-- Tag Management Modal -->
  {#if showTagManagement}
    <TagManagementModal onClose={() => (showTagManagement = false)} />
  {/if}
  <!-- Clear Log Confirmation -->
  {#if showClearLogConfirm}
    <ConfirmModal
      title={$t('archives.log.clearLogTitle')}
      message={$t('archives.log.clearLogConfirm')}
      confirmText={$t('archives.log.clearLogButton')}
      variant="danger"
      onConfirm={() => {
        clearLogMutation.mutate();
        showClearLogConfirm = false;
      }}
      onCancel={() => (showClearLogConfirm = false)}
    />
  {/if}
  <!-- Per-row Print Log entry delete confirmation (#1687) -->
  {#if pendingDeleteEntryId !== null}
    <ConfirmModal
      title={$t('archives.log.deleteEntryTitle')}
      message={$t('archives.log.deleteEntryConfirm')}
      confirmText={$t('common.delete')}
      variant="danger"
      onConfirm={() => {
        if (pendingDeleteEntryId !== null) deleteLogEntryMutation.mutate(pendingDeleteEntryId);
        pendingDeleteEntryId = null;
      }}
      onCancel={() => (pendingDeleteEntryId = null)}
    />
  {/if}
  {#if editingLogEntry !== null}
    <Dialog label={$t('archives.log.editEntryTitle')} onClose={() => (editingLogEntry = null)}>
      <div
        class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg w-full max-w-md mx-4 p-6"
      >
        <h3 class="text-lg font-semibold text-white mb-4">{$t('archives.log.editEntryTitle')}</h3>
        <p class="text-xs text-bambu-gray mb-4">{$t('archives.log.editEntryDescription')}</p>
        <div class="space-y-4">
          <div>
            <label class="block text-sm text-bambu-gray mb-1" for="log-status">
              {$t('editArchive.status')}
            </label>
            <select
              id="log-status"
              value={editingLogStatus}
              onchange={(e) => (editingLogStatus = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
            >
              <option value="completed">
                {$t('archives.log.statuses.completed', { defaultValue: 'completed' })}
              </option>
              <option value="failed">{$t('archives.log.statuses.failed', { defaultValue: 'failed' })}</option>
              <option value="stopped">
                {$t('archives.log.statuses.stopped', { defaultValue: 'stopped' })}
              </option>
              <option value="cancelled">
                {$t('archives.log.statuses.cancelled', { defaultValue: 'cancelled' })}
              </option>
              <option value="skipped">
                {$t('archives.log.statuses.skipped', { defaultValue: 'skipped' })}
              </option>
            </select>
          </div>
          <div>
            <label class="block text-sm text-bambu-gray mb-1" for="log-failureReason">
              {$t('editArchive.failureReason')}
            </label>
            <select
              id="log-failureReason"
              value={editingLogFailureReason}
              onchange={(e) => (editingLogFailureReason = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
            >
              <option value="">{$t('editArchive.selectReason')}</option>
              {#each FAILURE_REASON_KEYS as key (key)}
                <option value={key}>{$t(`editArchive.failureReasons.${key}`)}</option>
              {/each}
            </select>
          </div>
        </div>
        <div class="flex justify-end gap-2 mt-6">
          <Button variant="secondary" onclick={() => (editingLogEntry = null)}>{$t('common.cancel')}</Button>
          <Button
            variant="primary"
            onclick={() => {
              if (!editingLogEntry) return;
              const body: { failure_reason?: string | null; status?: string } = {};
              // Send failure_reason only if it changed — empty string
              // clears the classification (backend stores it as NULL).
              if (editingLogFailureReason !== (editingLogEntry.failure_reason || '')) {
                body.failure_reason = editingLogFailureReason || null;
              }
              if (editingLogStatus !== editingLogEntry.status) {
                body.status = editingLogStatus;
              }
              if (Object.keys(body).length === 0) {
                editingLogEntry = null;
                return;
              }
              updateLogEntryMutation.mutate({ id: editingLogEntry.id, body });
            }}
            disabled={updateLogEntryMutation.isPending}
          >
            {updateLogEntryMutation.isPending ? $t('editArchive.saving') : $t('common.save')}
          </Button>
        </div>
      </div>
    </Dialog>
  {/if}
</div>
