<script lang="ts">
  import {
    Clock,
    Trash2,
    X,
    AlertCircle,
    Calendar,
    Printer,
    Pencil,
    ListOrdered,
    ArrowUp,
    ArrowDown,
    CheckSquare,
    Square,
    List,
    GanttChart,
    Snail,
    Package,
    PlayCircle,
    Workflow,
  } from '@lucide/svelte';
  import { api, ApiError, type PrintQueueItem, type PrintQueueBulkUpdate } from '../../api/client';
  import { t as translate } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { resource, action } from './operations/requests.svelte';
  import BulkEditModal from './operations/BulkEditModal.svelte';
  import SortableQueueItem from './operations/SortableQueueItem.svelte';
  import SortableBatchRow from './operations/SortableBatchRow.svelte';
  import HistorySection from './operations/HistorySection.svelte';
  import GroupBatchModal from './operations/GroupBatchModal.svelte';
  import QueueStatsBar from './operations/QueueStatsBar.svelte';
  import QueueTimelineView from './operations/QueueTimelineView.svelte';
  import Button from '../Button.svelte';
  import ConfirmModal from './operations/ConfirmModal.svelte';
  import { hasPermission, hasAnyPermission } from '../auth.svelte';
  import PipelineRunsPage from './PipelineRunsPage.svelte';
  import PrintModal from './dispatch/PrintModal.svelte';
  import { queueDrag, setQueueDrag } from './operations/queueDrag.svelte';
  import { type TimeFormat, formatDuration, parseUTCDate } from '../../utils/date';
  import { type QueueRow, groupRows, formatWeight, canModify } from './operations/queue';
  const t = $derived($translate);

  let filterPrinter = $state<number | null>(null);
  let filterStatus = $state<string>('');
  let filterLocation = $state<string>('');
  let showClearHistoryConfirm = $state(false);
  let editItem = $state<PrintQueueItem | null>(null);
  let requeueItem = $state<PrintQueueItem | null>(null);
  let confirmAction = $state<{
    type: 'cancel' | 'remove' | 'stop';
    item: PrintQueueItem;
  } | null>(null);
  let selectedItems = $state<number[]>([]);
  let showBulkEditModal = $state(false);
  let resumeConfirm = $state<{
    printerId: number;
    printerName: string;
    skippedCount: number;
  } | null>(null);
  let historySortBy = $state<'date' | 'name' | 'printer'>(
    (() => {
      const saved = localStorage.getItem('queue.historySortBy');
      return saved === 'name' || saved === 'printer' ? saved : 'date';
    })(),
  );
  let historySortAsc = $state(
    (() => {
      const saved = localStorage.getItem('queue.historySortAsc');
      return saved !== null ? saved === 'true' : false;
    })(),
  );
  let pendingSortBy = $state<'position' | 'name' | 'printer' | 'time'>(
    (() => {
      const saved = localStorage.getItem('queue.pendingSortBy');
      return saved === 'name' || saved === 'printer' || saved === 'time' ? saved : 'position';
    })(),
  );
  let pendingSortAsc = $state(
    (() => {
      const saved = localStorage.getItem('queue.pendingSortAsc');
      return saved !== null ? saved === 'true' : true;
    })(),
  );
  let activeTab = $state<'queue' | 'history' | 'timeline' | 'pipelines'>(
    (() => {
      // URL deep-link wins so the legacy /pipelines/runs redirect lands on the
      // right tab. localStorage holds the per-user last-selected fallback.
      const search = new URLSearchParams(window.location.search);
      const url = search.get('tab');
      if (url === 'pipelines' || url === 'history' || url === 'timeline' || url === 'queue') {
        return url;
      }
      const saved = localStorage.getItem('queue.activeTab');
      if (saved === 'history' || saved === 'timeline' || saved === 'pipelines') return saved;
      return 'queue';
    })(),
  );
  let activeLayout = $state<'position' | 'printer'>(
    (() => {
      const saved = localStorage.getItem('queue.activeLayout');
      return saved === 'printer' ? 'printer' : 'position';
    })(),
  );
  let batchCollapsed = $state<Record<number, boolean>>(
    (() => {
      try {
        const saved = localStorage.getItem('queue.batchCollapsed');
        const parsed: unknown = saved && JSON.parse(saved);
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
        const collapsed: Record<number, boolean> = {};
        for (const [id, value] of Object.entries(parsed)) {
          if (typeof value === 'boolean' && Number.isSafeInteger(Number(id))) collapsed[Number(id)] = value;
        }
        return collapsed;
      } catch {
        return {};
      }
    })(),
  );

  let groupBatchModal = $state(false);
  let ungroupBatchId = $state<number | null>(null);
  $effect(() => {
    localStorage.setItem('queue.historySortBy', historySortBy);
  });
  $effect(() => {
    localStorage.setItem('queue.historySortAsc', String(historySortAsc));
  });
  $effect(() => {
    localStorage.setItem('queue.pendingSortBy', pendingSortBy);
  });
  $effect(() => {
    localStorage.setItem('queue.pendingSortAsc', String(pendingSortAsc));
  });
  $effect(() => {
    localStorage.setItem('queue.activeTab', activeTab);
  });
  $effect(() => {
    localStorage.setItem('queue.activeLayout', activeLayout);
  });
  $effect(() => {
    localStorage.setItem('queue.batchCollapsed', JSON.stringify(batchCollapsed));
  });
  const settingsRequest = resource(() => api.getSettings());
  const settings = $derived(settingsRequest.data);
  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');
  const queueRequest = resource(
    () => api.getQueue(filterPrinter || undefined, filterStatus || undefined),
    undefined,
    5000,
  );
  const queue = $derived(queueRequest.data);
  const isLoading = $derived(queueRequest.isLoading);
  const isError = $derived(queueRequest.isError);
  const refetch = queueRequest.refresh;
  const printersRequest = resource(() => api.getPrinters());
  const printers = $derived(printersRequest.data);
  const sjfMutation = action({
    mutationFn: (enabled: boolean) => api.updateSettings({ queue_shortest_first: enabled }),
    onSuccess: () => {
      void settingsRequest.refresh();
    },
  });
  const cancelMutation = action({
    mutationFn: (id: number) => api.cancelQueueItem(id),
    onSuccess: () => {
      void queueRequest.refresh();
      showToast(t('queue.toast.cancelled'));
    },
    onError: () => showToast(t('queue.toast.cancelFailed'), 'error'),
  });
  const removeMutation = action({
    mutationFn: (id: number) => api.removeFromQueue(id),
    onSuccess: () => {
      void queueRequest.refresh();
      showToast(t('queue.toast.removed'));
    },
    onError: () => showToast(t('queue.toast.removeFailed'), 'error'),
  });
  const stopMutation = action({
    mutationFn: (id: number) => api.stopQueueItem(id),
    onSuccess: () => {
      void queueRequest.refresh();
      showToast(t('queue.toast.stopped'));
    },
    onError: () => showToast(t('queue.toast.stopFailed'), 'error'),
  });
  type FilamentDeficit = {
    slot_id: number;
    required_grams: number;
    remaining_grams: number | null;
  };

  function isDeficit(value: unknown): value is FilamentDeficit {
    return (
      !!value &&
      typeof value === 'object' &&
      'slot_id' in value &&
      typeof value.slot_id === 'number' &&
      'required_grams' in value &&
      typeof value.required_grams === 'number' &&
      'remaining_grams' in value &&
      (value.remaining_grams === null || typeof value.remaining_grams === 'number')
    );
  }

  let filamentShortConfirm = $state<{
    itemId: number;
    deficit: FilamentDeficit[];
  } | null>(null);
  const startMutation = action({
    mutationFn: ({ id, skipFilamentCheck }: { id: number; skipFilamentCheck?: boolean }) =>
      api.startQueueItem(id, { skipFilamentCheck }),
    onSuccess: () => {
      void queueRequest.refresh();
      showToast(t('queue.toast.released'));
      filamentShortConfirm = null;
    },
    onError: (error: unknown, variables) => {
      if (error instanceof ApiError && error.status === 409 && error.code === 'insufficient_filament') {
        const deficit = error.detail?.deficit;
        if (Array.isArray(deficit) && deficit.every(isDeficit)) {
          filamentShortConfirm = { itemId: variables.id, deficit };
          return;
        }
      }
      showToast(t('queue.toast.startFailed'), 'error');
    },
  });
  const reorderMutation = action({
    mutationFn: (items: { id: number; position: number }[]) => api.reorderQueue(items),
    onSuccess: () => {
      void queueRequest.refresh();
    },
    onError: () => showToast(t('queue.toast.reorderFailed'), 'error'),
  });
  const clearHistoryMutation = action({
    mutationFn: async () => {
      const historyItems =
        queue?.filter((i) => ['completed', 'failed', 'skipped', 'cancelled'].includes(i.status)) || [];
      for (const item of historyItems) {
        await api.removeFromQueue(item.id);
      }
      return historyItems.length;
    },
    onSuccess: (count) => {
      void queueRequest.refresh();
      showToast(t('queue.toast.historyCleared', { count }));
    },
    onError: () => showToast(t('queue.toast.clearHistoryFailed'), 'error'),
  });
  const bulkUpdateMutation = action({
    mutationFn: (data: PrintQueueBulkUpdate) => api.bulkUpdateQueue(data),
    onSuccess: (result) => {
      void queueRequest.refresh();
      selectedItems = [];
      showBulkEditModal = false;
      showToast(result.message);
    },
    onError: () => showToast(t('queue.toast.updateFailed'), 'error'),
  });
  const bulkCancelMutation = action({
    mutationFn: async (ids: number[]) => {
      for (const id of ids) {
        await api.cancelQueueItem(id);
      }
      return ids.length;
    },
    onSuccess: (count) => {
      void queueRequest.refresh();
      selectedItems = [];
      showToast(t('queue.toast.bulkCancelled', { count }));
    },
    onError: () => showToast(t('queue.toast.bulkCancelFailed'), 'error'),
  });
  const resumeAfterFailureMutation = action({
    mutationFn: (printerId: number) => api.resumeQueueAfterFailure(printerId),
    onSuccess: (result) => {
      void queueRequest.refresh();
      resumeConfirm = null;
      showToast(
        t('queue.toast.resumedAfterFailure', {
          restored: result.restored,
          acknowledged: result.acknowledged,
        }),
      );
    },
    onError: () => showToast(t('queue.toast.resumeAfterFailureFailed'), 'error'),
  });
  const createBatchMutation = action({
    mutationFn: (data: { name: string; item_ids: number[] }) => api.createBatch(data),
    onSuccess: (batch) => {
      void queueRequest.refresh();
      selectedItems = [];
      groupBatchModal = false;
      // New batches start expanded so the user sees what they just grouped.
      batchCollapsed = { ...batchCollapsed, [batch.id]: false };
      showToast(t('queue.toast.batchCreated', { name: batch.name }));
    },
    onError: () => showToast(t('queue.toast.batchCreateFailed'), 'error'),
  });
  const ungroupBatchMutation = action({
    mutationFn: (id: number) => api.ungroupBatch(id),
    onSuccess: (result) => {
      void queueRequest.refresh();
      ungroupBatchId = null;
      showToast(t('queue.toast.batchUngrouped', { count: result.ungrouped_count }));
    },
    onError: () => showToast(t('queue.toast.batchUngroupFailed'), 'error'),
  });
  const handleToggleSelect = (id: number) => {
    selectedItems = selectedItems.includes(id) ? selectedItems.filter((x) => x !== id) : [...selectedItems, id];
  };
  const uniqueLocations = $derived.by(() => {
    const locations = new Set<string>();
    printers?.forEach((p) => {
      if (p.location) locations.add(p.location);
    });
    // Also include locations from queue items (for model-based assignments)
    queue?.forEach((item) => {
      if (item.target_location) locations.add(item.target_location);
    });
    return Array.from(locations).sort();
  });
  const matchesLocationFilter = (item: PrintQueueItem): boolean => {
    if (!filterLocation) return true;
    // For model-based assignments, check target_location
    if (item.target_location) return item.target_location === filterLocation;
    // For printer-based assignments, check the printer's location
    if (item.printer_id) {
      const printer = printers?.find((p) => p.id === item.printer_id);
      return printer?.location === filterLocation;
    }
    return false;
  };
  const pendingItems = $derived.by(() => {
    let items = queue?.filter((i) => i.status === 'pending') || [];

    // Apply location filter
    if (filterLocation) {
      items = items.filter(matchesLocationFilter);
    }

    // Helper to get scheduled time as timestamp (ASAP/placeholder = 0 for earliest)
    const getScheduledTime = (item: PrintQueueItem): number => {
      if (!item.scheduled_time) return 0;
      const time = parseUTCDate(item.scheduled_time)?.getTime() ?? 0;
      // Placeholder dates (> 6 months out) are treated as ASAP
      const sixMonthsFromNow = Date.now() + 180 * 24 * 60 * 60 * 1000;
      return time > sixMonthsFromNow ? 0 : time;
    };

    // When SJF is enabled, override sort to match scheduler order
    if (settings?.queue_shortest_first) {
      return [...items].sort((a, b) => {
        // Group by printer first (nulls = model-based, grouped by target_model)
        const aPrinter = a.printer_id ?? -(a.target_model?.charCodeAt(0) ?? 0);
        const bPrinter = b.printer_id ?? -(b.target_model?.charCodeAt(0) ?? 0);
        if (aPrinter !== bPrinter) return aPrinter - bPrinter;
        // Within same printer/model: jumped items first (starvation guard)
        const aJumped = a.been_jumped ? 1 : 0;
        const bJumped = b.been_jumped ? 1 : 0;
        if (aJumped !== bJumped) return bJumped - aJumped;
        // Shortest print time next (nulls last)
        const aTime = a.print_time_seconds ?? Infinity;
        const bTime = b.print_time_seconds ?? Infinity;
        if (aTime !== bTime) return aTime - bTime;
        // Position as tiebreaker
        return a.position - b.position;
      });
    }

    return [...items].sort((a, b) => {
      let cmp: number;
      if (pendingSortBy === 'name') {
        const aName = a.archive_name || a.library_file_name || '';
        const bName = b.archive_name || b.library_file_name || '';
        cmp = aName.localeCompare(bName);
      } else if (pendingSortBy === 'printer') {
        cmp = (a.printer_name || '').localeCompare(b.printer_name || '');
      } else if (pendingSortBy === 'time') {
        // Sort by scheduled start time (when print will begin)
        cmp = getScheduledTime(a) - getScheduledTime(b);
      } else {
        cmp = a.position - b.position;
      }
      return pendingSortAsc ? cmp : -cmp;
    });
  });
  const handleSelectAll = () => {
    const allPendingIds = pendingItems.map((i) => i.id);
    if (selectedItems.length === allPendingIds.length) {
      selectedItems = [];
    } else {
      selectedItems = allPendingIds;
    }
  };
  const activeItems = $derived.by(() => {
    let items = queue?.filter((i) => i.status === 'printing') || [];
    if (filterLocation) {
      items = items.filter(matchesLocationFilter);
    }
    return items;
  });
  const activePrinterIds = $derived.by(() => {
    const ids = new Set<number>();
    activeItems.forEach((item) => {
      if (item.printer_id) ids.add(item.printer_id);
    });
    return Array.from(ids);
  });

  const activeKey = $derived(activePrinterIds.join(','));
  const statuses = resource(
    async () => {
      const ids = activeKey ? activeKey.split(',').map(Number) : [];
      const responses = await Promise.allSettled(ids.map((id) => api.getPrinterStatus(id)));
      const byId = new Map<number, Awaited<ReturnType<typeof api.getPrinterStatus>>>();
      responses.forEach((result, index) => {
        if (result.status === 'fulfilled') byId.set(ids[index], result.value);
      });
      return byId;
    },
    () => !!activeKey,
    5000,
  );
  const printerStatusMap = $derived.by(() => {
    const map: Record<number, { progress?: number; remaining_time?: number; state?: string }> = {};
    statuses.data?.forEach((value, id) => {
      map[id] = {
        progress: value.progress ?? undefined,
        remaining_time: value.remaining_time ?? undefined,
        state: value.state ?? undefined,
      };
    });
    return map;
  });

  const historyItems = $derived.by(() => {
    let items = queue?.filter((i) => ['completed', 'failed', 'skipped', 'cancelled'].includes(i.status)) || [];
    if (filterLocation) {
      items = items.filter(matchesLocationFilter);
    }
    return [...items].sort((a, b) => {
      let cmp: number;
      if (historySortBy === 'name') {
        const aName = a.archive_name || a.library_file_name || '';
        const bName = b.archive_name || b.library_file_name || '';
        cmp = aName.localeCompare(bName);
      } else if (historySortBy === 'printer') {
        cmp = (a.printer_name || '').localeCompare(b.printer_name || '');
      } else {
        // Default: by date - most recent first (desc) is the natural order
        cmp =
          (parseUTCDate(b.completed_at || b.created_at)?.getTime() ?? 0) -
          (parseUTCDate(a.completed_at || a.created_at)?.getTime() ?? 0);
      }
      return historySortAsc ? -cmp : cmp;
    });
  });
  const totalQueueTime = $derived.by(() => {
    return pendingItems.reduce((acc, item) => acc + (item.print_time_seconds || 0), 0);
  });
  const totalWeight = $derived.by(() => {
    return pendingItems.reduce((acc, item) => acc + (item.filament_used_grams || 0), 0);
  });

  const drag = queueDrag((activeId, overId) => {
    if (!hasPermission('queue:reorder') || reorderMutation.isPending) return;
    const batch = typeof activeId === 'string' ? Number(activeId.slice('batch-'.length)) : null;
    const multiple = typeof activeId === 'number' && selectedItems.includes(activeId);
    const selected = new Set(selectedItems);
    const moving = pendingItems.filter((item) =>
      batch !== null ? item.batch_id === batch : multiple ? selected.has(item.id) : item.id === activeId,
    );
    if (!moving.length) return;
    const target =
      typeof overId === 'string'
        ? pendingItems.find((item) => item.batch_id === Number(overId.slice('batch-'.length)))
        : pendingItems.find((item) => item.id === overId);
    if (!target || moving.includes(target)) return;
    const block = new Set(moving);
    const reordered = pendingItems.filter((item) => !block.has(item));
    const downward = pendingItems.indexOf(moving[0]) < pendingItems.indexOf(target);
    reordered.splice(reordered.indexOf(target) + Number(downward), 0, ...moving);
    void reorderMutation.mutate(reordered.map((item, index) => ({ id: item.id, position: index + 1 })));
  });
  setQueueDrag(drag);
  const groupedRows = $derived(groupRows(pendingItems, t('queue.batch.defaultName')));
  const activeDragId = $derived(drag.active);
  const dragBatch = $derived(
    typeof activeDragId === 'string'
      ? pendingItems.filter((item) => 'batch-' + item.batch_id === activeDragId)
      : [],
  );
  const multiDrag = $derived(
    typeof activeDragId === 'number' && selectedItems.includes(activeDragId) && selectedItems.length > 1,
  );
  $effect(() => {
    const current = new Set(pendingItems.map((item) => item.id));
    if (selectedItems.some((id) => !current.has(id)))
      selectedItems = selectedItems.filter((id) => current.has(id));
  });

  const canGroupSelected = $derived.by(() => {
    if (selectedItems.length < 2) return false;
    const ungrouped = new Set(pendingItems.filter((item) => item.batch_id == null).map((item) => item.id));
    return selectedItems.every((id) => ungrouped.has(id));
  });
  const toggleBatchCollapsed = (id: number) => {
    batchCollapsed = { ...batchCollapsed, [id]: !(batchCollapsed[id] ?? true) };
  };
  type PrinterBucket = {
    key: string;
    printerId: number | null;
    targetModel: string | null;
    label: string;
    isUnassigned: boolean;
    rows: QueueRow[];
  };
  const printerBuckets = $derived.by(() => {
    const buckets = new Map<string, PrinterBucket>();
    const bucketForItem = (
      item: PrintQueueItem,
    ): {
      key: string;
      label: string;
      printerId: number | null;
      targetModel: string | null;
      isUnassigned: boolean;
    } => {
      if (item.printer_id) {
        return {
          key: `printer:${item.printer_id}`,
          label: item.printer_name || `Printer #${item.printer_id}`,
          printerId: item.printer_id,
          targetModel: null,
          isUnassigned: false,
        };
      }
      if (item.target_model) {
        return {
          key: `model:${item.target_model}`,
          label: `${t('queue.filter.any')} ${item.target_model}`,
          printerId: null,
          targetModel: item.target_model,
          isUnassigned: false,
        };
      }
      return {
        key: 'unassigned',
        label: t('queue.filter.unassigned'),
        printerId: null,
        targetModel: null,
        isUnassigned: true,
      };
    };

    for (const row of groupedRows) {
      const representative = row.kind === 'item' ? row.item : row.items[0];
      if (!representative) continue;
      const meta = bucketForItem(representative);
      if (!buckets.has(meta.key)) {
        buckets.set(meta.key, { ...meta, rows: [] });
      }
      buckets.get(meta.key)!.rows.push(row);
    }
    return Array.from(buckets.values()).sort((a, b) => {
      if (a.isUnassigned && !b.isUnassigned) return 1;
      if (!a.isUnassigned && b.isUnassigned) return -1;
      return a.label.localeCompare(b.label);
    });
  });
  const gateBlockedPrinters = $derived.by(() => {
    const counts = new Map<number, { name: string; count: number }>();
    queue?.forEach((item) => {
      if (
        item.status === 'skipped' &&
        item.error_message === 'Previous print failed or was aborted' &&
        item.printer_id
      ) {
        const existing = counts.get(item.printer_id);
        if (existing) {
          existing.count += 1;
        } else {
          counts.set(item.printer_id, {
            name: item.printer_name || `Printer #${item.printer_id}`,
            count: 1,
          });
        }
      }
    });
    return Array.from(counts.entries())
      .map(([printerId, { name, count }]) => ({
        printerId,
        printerName: name,
        skippedCount: count,
      }))
      .sort((a, b) => a.printerName.localeCompare(b.printerName));
  });
  const aggregateForRows = (rows: QueueRow[]) => {
    let count = 0;
    let time = 0;
    let weight = 0;
    for (const row of rows) {
      const items = row.kind === 'item' ? [row.item] : row.items;
      for (const item of items) {
        count += 1;
        time += item.print_time_seconds || 0;
        weight += item.filament_used_grams || 0;
      }
    }
    return { count, time, weight };
  };
  const tabs = $derived([
    { id: 'queue', label: t('queue.tabs.queue'), icon: Clock, count: pendingItems.length + activeItems.length },
    { id: 'history', label: t('queue.tabs.history'), icon: ListOrdered, count: historyItems.length },
    { id: 'timeline', label: t('queue.tabs.timeline'), icon: GanttChart, count: null },
    { id: 'pipelines', label: t('queue.tabs.pipelines'), icon: Workflow, count: null },
  ] as const);
</script>

{#snippet queueItem(item: PrintQueueItem)}
  <SortableQueueItem
    {item}
    onEdit={() => (editItem = item)}
    onCancel={() => (confirmAction = { type: 'cancel', item })}
    onStop={() => (confirmAction = { type: 'stop', item })}
    onStart={() => startMutation.mutate({ id: item.id })}
    {timeFormat}
    {hasPermission}
    {canModify}
    {t}
    isSelected={selectedItems.includes(item.id)}
    onToggleSelect={() => handleToggleSelect(item.id)}
    status={item.printer_id ? statuses.data?.get(item.printer_id) : undefined}
  />
{/snippet}

{#snippet queueRows(rows: QueueRow[])}
  {#each rows as row (row.kind === 'item' ? row.item.id : 'batch-' + row.batchId)}
    {#if row.kind === 'item'}
      {@render queueItem(row.item)}
    {:else}
      <SortableBatchRow
        batchRow={row}
        collapsed={batchCollapsed[row.batchId] ?? true}
        onToggleBatch={() => toggleBatchCollapsed(row.batchId)}
        onUngroup={() => (ungroupBatchId = row.batchId)}
        {queueItem}
        {selectedItems}
        {handleToggleSelect}
        {hasPermission}
        {t}
        agg={aggregateForRows([row])}
      />
    {/if}
  {/each}
{/snippet}

<div class="p-4 md:p-8">
  <div class="flex items-center justify-between mb-6">
    <div>
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <ListOrdered class="w-7 h-7 text-bambu-green" />
        {t('queue.title')}
      </h1>
      <p class="text-bambu-gray mt-1">{t('queue.subtitle')}</p>
    </div>
  </div>
  <div class="flex flex-wrap gap-1 border-b border-bambu-dark-tertiary mb-6">
    {#each tabs as { id, label, icon: Icon, count } (id)}
      <button
        onclick={() => (activeTab = id)}
        class={`px-2 sm:px-4 py-2.5 text-sm flex items-center justify-center gap-1 sm:gap-2 max-sm:grow max-sm:min-h-[44px] border-b-2 -mb-px transition-colors whitespace-nowrap ${
          activeTab === id
            ? 'text-white border-bambu-green font-medium'
            : 'text-bambu-gray border-transparent hover:text-white'
        }`}
      >
        <Icon class="w-4 h-4" />
        {label}
        {#if count !== null && count > 0}
          <span
            class={`text-xs px-1.5 py-0.5 rounded-full ${
              activeTab === id ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark-tertiary text-bambu-gray'
            }`}
          >
            {count}
          </span>
        {/if}
      </button>
    {/each}
  </div>
  {#if activeTab !== 'pipelines'}
    <QueueStatsBar
      activeCount={activeItems.length}
      pendingCount={pendingItems.length}
      totalTime={totalQueueTime}
      {totalWeight}
      historyCount={historyItems.length}
      {t}
    />
  {/if}
  {#if activeTab === 'queue' && gateBlockedPrinters.length > 0 && hasPermission('queue:update_all')}
    <div class="mb-4 space-y-2">
      {#each gateBlockedPrinters as { printerId, printerName, skippedCount } (printerId)}
        <div
          class="flex items-center gap-3 px-4 py-3 bg-orange-50 dark:bg-orange-500/10 border border-orange-300 dark:border-orange-500/30 rounded-lg"
        >
          <AlertCircle class="w-5 h-5 text-orange-600 dark:text-orange-400 flex-shrink-0" />
          <div class="flex-1 min-w-0">
            <div class="text-sm text-orange-800 dark:text-orange-200">
              {t('queue.resumeAfterFailure.banner', {
                printer: printerName,
                count: skippedCount,
              })}
            </div>
            <div class="text-xs text-orange-800/80 dark:text-orange-200/70 mt-0.5">
              {t('queue.resumeAfterFailure.bannerHint')}
            </div>
          </div>
          <button
            onclick={() => (resumeConfirm = { printerId, printerName, skippedCount })}
            class="flex items-center gap-1.5 px-3 py-1.5 bg-orange-100 dark:bg-orange-500/20 hover:bg-orange-200 dark:hover:bg-orange-500/30 text-orange-900 dark:text-orange-100 text-sm rounded-md border border-orange-300 dark:border-orange-500/40 transition-colors flex-shrink-0"
          >
            <PlayCircle class="w-4 h-4" />
            {t('queue.resumeAfterFailure.button')}
          </button>
        </div>
      {/each}
    </div>
  {/if}
  {#if activeTab !== 'pipelines'}
    <div class="flex flex-wrap items-center gap-2 sm:gap-4 mb-6">
      <select
        class="px-2 sm:px-3 py-2 text-sm sm:text-base bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none min-w-0 flex-1 sm:flex-none"
        aria-label={t('queue.filter.allPrinters')}
        value={filterPrinter === -1 ? 'unassigned' : filterPrinter || ''}
        onchange={(e) => {
          const val = e.currentTarget.value;
          if (val === 'unassigned') filterPrinter = -1;
          else if (val === '') filterPrinter = null;
          else filterPrinter = Number(val);
        }}
      >
        <option value="">{t('queue.filter.allPrinters')}</option>
        <option value="unassigned">{t('queue.filter.unassigned')}</option>
        {#each printers as p (p.id)}
          <option value={p.id}>{p.name}</option>
        {/each}
      </select>
      <select
        class="px-2 sm:px-3 py-2 text-sm sm:text-base bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none min-w-0 flex-1 sm:flex-none"
        aria-label={t('queue.filter.allStatus')}
        value={filterStatus}
        onchange={(e) => (filterStatus = e.currentTarget.value)}
      >
        <option value="">{t('queue.filter.allStatus')}</option>
        <option value="pending">{t('queue.status.pending')}</option>
        <option value="printing">{t('queue.status.printing')}</option>
        <option value="completed">{t('queue.status.completed')}</option>
        <option value="failed">{t('queue.status.failed')}</option>
        <option value="skipped">{t('queue.status.skipped')}</option>
        <option value="cancelled">{t('queue.status.cancelled')}</option>
      </select>
      {#if uniqueLocations.length > 0}
        <select
          class="px-2 sm:px-3 py-2 text-sm sm:text-base bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none min-w-0 flex-1 sm:flex-none"
          aria-label={t('queue.filter.allLocations')}
          value={filterLocation}
          onchange={(e) => (filterLocation = e.currentTarget.value)}
        >
          <option value="">{t('queue.filter.allLocations')}</option>
          {#each uniqueLocations as loc (loc)}
            <option value={loc}>{loc}</option>
          {/each}
        </select>
      {/if}
      <div class="hidden sm:block flex-1"></div>
      {#if activeTab === 'history' && historyItems.length > 0}
        <Button
          class="w-full sm:w-auto"
          variant="secondary"
          size="sm"
          onclick={() => (showClearHistoryConfirm = true)}
          disabled={!hasPermission('queue:delete_all')}
          title={!hasPermission('queue:delete_all') ? t('queue.permissions.noClearHistory') : undefined}
        >
          <Trash2 class="w-4 h-4" />
          {t('queue.clearHistory')}
        </Button>
      {/if}
    </div>
  {/if}
  {#if activeTab === 'queue'}
    <div class="flex flex-wrap items-center gap-3 mb-6">
      <div
        class="inline-flex items-center bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg p-0.5"
      >
        <button
          class={`px-3 py-1.5 text-xs sm:text-sm rounded-md transition-colors flex items-center gap-1.5 ${
            activeLayout === 'position' ? 'bg-bambu-dark-tertiary text-white' : 'text-bambu-gray hover:text-white'
          }`}
          onclick={() => (activeLayout = 'position')}
          title={t('queue.layout.flatList')}
        >
          <List class="w-3.5 h-3.5" />
          <span class="hidden sm:inline">{t('queue.layout.flatList')}</span>
        </button>
        <button
          class={`px-3 py-1.5 text-xs sm:text-sm rounded-md transition-colors flex items-center gap-1.5 ${
            activeLayout === 'printer' ? 'bg-bambu-dark-tertiary text-white' : 'text-bambu-gray hover:text-white'
          }`}
          onclick={() => (activeLayout = 'printer')}
          title={t('queue.layout.groupByPrinter')}
        >
          <Printer class="w-3.5 h-3.5" />
          <span class="hidden sm:inline">{t('queue.layout.byPrinter')}</span>
        </button>
      </div>
      <button
        onclick={() => {
          const newValue = !(settings?.queue_shortest_first ?? false);
          sjfMutation.mutate(newValue);
        }}
        class={`flex items-center gap-1 px-2 py-1.5 text-xs rounded-lg border transition-colors ${
          settings?.queue_shortest_first
            ? 'bg-bambu-green/20 border-bambu-green text-bambu-green'
            : 'bg-bambu-dark-secondary border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
        }`}
        title={t('queue.sjf.name')}
        aria-label={t('queue.sjf.label')}
        aria-pressed={settings?.queue_shortest_first ?? false}
      >
        <Snail class="w-4 h-4" />
        <span class="hidden sm:inline">{t('queue.sjf.label')}</span>
        <span
          class={`w-1.5 h-1.5 rounded-full ${settings?.queue_shortest_first ? 'bg-bambu-green' : 'bg-bambu-gray'}`}
        ></span>
      </button>
    </div>
  {/if}
  {#if activeTab === 'pipelines'}
    <PipelineRunsPage />
  {:else if isLoading}
    <div class="text-center py-12 text-bambu-gray">{t('common.loading')}</div>
  {:else if isError}
    <div
      class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow p-6 sm:p-12 text-center border-dashed"
    >
      <p role="alert" class="text-bambu-gray mb-4">{t('common.errorLoading')}</p>
      <Button variant="secondary" onclick={() => refetch()}>{t('common.retry')}</Button>
    </div>
  {:else if activeTab === 'queue' && queue && activeItems.length + pendingItems.length === 0}
    <div
      class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow p-6 sm:p-12 text-center border-dashed"
    >
      <Calendar class="w-16 h-16 text-bambu-gray mx-auto mb-4 opacity-50" />
      <h3 class="text-xl font-medium text-white mb-2">
        {t(filterPrinter || filterStatus || filterLocation ? 'queue.empty.noMatches' : 'queue.empty.title')}
      </h3>
      {#if filterPrinter || filterStatus || filterLocation}
        <Button
          variant="secondary"
          onclick={() => {
            filterPrinter = null;
            filterStatus = '';
            filterLocation = '';
          }}
        >
          {t('fileManager.clearFilters')}
        </Button>
      {:else}
        <p class="text-bambu-gray max-w-md mx-auto mb-6">{t('queue.empty.activeGuidance')}</p>
        <div class="flex flex-wrap items-center justify-center gap-3">
          <Button onclick={() => history.pushState(null, '', '/archives')}>
            {t('queue.empty.addFromArchives')}
          </Button>
          <Button variant="secondary" onclick={() => history.pushState(null, '', '/files')}>
            {t('queue.empty.uploadFile')}
          </Button>
        </div>
      {/if}
    </div>
  {:else if queue?.length === 0}
    <div
      class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow p-12 text-center border-dashed"
    >
      <Calendar class="w-16 h-16 text-bambu-gray mx-auto mb-4 opacity-50" />
      <h3 class="text-xl font-medium text-white mb-2">{t('queue.empty.title')}</h3>
      <p class="text-bambu-gray max-w-md mx-auto">{t('queue.empty.description')}</p>
    </div>
  {:else if activeTab === 'timeline'}
    <QueueTimelineView
      queueItems={queue || []}
      printers={printers || []}
      printerStatuses={printerStatusMap}
      onItemClick={(item) => {
        if (item.status === 'pending' || item.status === 'printing') {
          if (!canModify('queue', 'update', item.created_by_id)) return;
        } else if (!hasPermission('queue:create')) return;
        if (['completed', 'failed', 'skipped', 'cancelled'].includes(item.status)) {
          requeueItem = item;
        } else if (item.status === 'pending') {
          editItem = item;
        } else if (item.status === 'printing') {
          confirmAction = { type: 'stop', item };
        }
      }}
      {t}
    />
  {:else if activeTab === 'history'}
    <HistorySection
      items={historyItems}
      sortBy={historySortBy}
      sortAsc={historySortAsc}
      onSortByChange={(sort) => (historySortBy = sort)}
      onSortAscToggle={() => (historySortAsc = !historySortAsc)}
      onRemove={(item) => (confirmAction = { type: 'remove', item })}
      onRequeue={(item) => (requeueItem = item)}
      {timeFormat}
      {batchCollapsed}
      {toggleBatchCollapsed}
      {hasPermission}
      {canModify}
      {t}
    />
  {:else}
    <div class="space-y-6 sm:space-y-8">
      {#if activeItems.length > 0}
        <div>
          <h2 class="text-base sm:text-lg font-semibold text-white mb-3 sm:mb-4 flex items-center gap-2">
            <div class="w-2 h-2 rounded-full bg-blue-400 animate-pulse"></div>
            {t('queue.sections.currentlyPrinting')}
          </h2>
          <div class="space-y-2 sm:space-y-3">
            {#each activeItems as item (item.id)}
              {@render queueItem(item)}
            {/each}
          </div>
        </div>
      {/if}
      {#if pendingItems.length > 0}
        <div>
          <div class="flex flex-wrap items-center justify-between gap-2 mb-3 sm:mb-4">
            <h2 class="text-base sm:text-lg font-semibold text-white flex items-center gap-2">
              <Clock class="w-4 h-4 sm:w-5 sm:h-5 text-yellow-600 dark:text-yellow-400" />
              {t('queue.sections.queued')}
              <span class="text-xs sm:text-sm font-normal text-bambu-gray">
                ({t('queue.itemCount', { count: pendingItems.length })})
              </span>
              <span class="hidden sm:inline text-xs text-bambu-gray ml-2" title={t('queue.reorderHint')}>
                {t('queue.dragToReorder')}
              </span>
            </h2>
            <div class="flex items-center gap-2">
              <select
                class="px-2 sm:px-3 py-1.5 text-xs sm:text-sm bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                aria-label={t('queue.sort.byPosition')}
                value={pendingSortBy}
                onchange={(e) =>
                  (pendingSortBy = e.currentTarget.value as 'position' | 'name' | 'printer' | 'time')}
              >
                <option value="position">{t('queue.sort.byPosition')}</option>
                <option value="name">{t('queue.sort.byName')}</option>
                <option value="printer">{t('queue.sort.byPrinter')}</option>
                <option value="time">{t('queue.sort.bySchedule')}</option>
              </select>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => (pendingSortAsc = !pendingSortAsc)}
                title={pendingSortAsc ? t('common.ascending') : t('common.descending')}
                class="px-2"
              >
                {#if pendingSortAsc}
                  <ArrowUp class="w-4 h-4" />
                {:else}
                  <ArrowDown class="w-4 h-4" />
                {/if}
              </Button>
            </div>
          </div>
          <div class="flex flex-wrap items-center gap-2 sm:gap-3 mb-3 sm:mb-4 p-2 sm:p-3 bg-bambu-dark rounded-lg">
            <Button
              variant="ghost"
              size="sm"
              onclick={handleSelectAll}
              class="flex items-center gap-1.5 sm:gap-2 text-xs sm:text-sm"
            >
              {#if selectedItems.length === pendingItems.length && pendingItems.length > 0}
                <CheckSquare class="w-4 h-4 text-bambu-green" />
              {:else}
                <Square class="w-4 h-4" />
              {/if}
              {selectedItems.length === pendingItems.length && pendingItems.length > 0
                ? t('queue.bulkEdit.deselectAll')
                : t('queue.bulkEdit.selectAll')}
            </Button>
            {#if selectedItems.length > 0}
              <span class="text-xs sm:text-sm text-bambu-gray">
                {t('queue.bulkEdit.selected', { count: selectedItems.length })}
              </span>
              <div class="hidden sm:block h-4 w-px bg-bambu-dark-tertiary"></div>
              {#if canGroupSelected}
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => (groupBatchModal = true)}
                  class="flex items-center gap-1.5 sm:gap-2 text-xs sm:text-sm text-cyan-700 dark:text-cyan-300 hover:text-cyan-900 dark:hover:text-cyan-200"
                  title={t('queue.batch.groupAsBatch')}
                >
                  <Package class="w-3.5 h-3.5 sm:w-4 sm:h-4" />
                  <span class="hidden sm:inline">{t('queue.batch.groupAsBatch')}</span>
                </Button>
              {/if}
              <Button
                variant="ghost"
                size="sm"
                onclick={() => (showBulkEditModal = true)}
                class="flex items-center gap-1.5 sm:gap-2 text-xs sm:text-sm text-bambu-green hover:text-bambu-green-light"
                disabled={!hasAnyPermission('queue:update_own', 'queue:update_all')}
                title={!hasAnyPermission('queue:update_own', 'queue:update_all')
                  ? t('queue.permissions.noEditItems')
                  : t('queue.bulkEdit.editSelected')}
              >
                <Pencil class="w-3.5 h-3.5 sm:w-4 sm:h-4" />
                <span class="hidden sm:inline">{t('queue.bulkEdit.editSelected')}</span>
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => bulkCancelMutation.mutate(selectedItems)}
                class="flex items-center gap-1.5 sm:gap-2 text-xs sm:text-sm text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300"
                disabled={bulkCancelMutation.isPending ||
                  !hasAnyPermission('queue:delete_own', 'queue:delete_all')}
                title={!hasAnyPermission('queue:delete_own', 'queue:delete_all')
                  ? t('queue.permissions.noCancelItems')
                  : t('queue.bulkEdit.cancelSelected')}
              >
                <X class="w-3.5 h-3.5 sm:w-4 sm:h-4" />
                <span class="hidden sm:inline">{t('queue.bulkEdit.cancelSelected')}</span>
              </Button>
            {/if}
          </div>
          {#if activeLayout === 'position'}
            <div class="space-y-2 sm:space-y-3">
              {@render queueRows(groupedRows)}
            </div>
          {:else}
            <div class="space-y-4">
              {#each printerBuckets as bucket}
                {@const agg = aggregateForRows(bucket.rows)}
                <div>
                  <div
                    class="flex items-center gap-3 px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-t-lg"
                  >
                    <Printer
                      class={`w-4 h-4 ${bucket.isUnassigned ? 'text-orange-600 dark:text-orange-400' : bucket.targetModel ? 'text-blue-600 dark:text-blue-400' : 'text-bambu-green'}`}
                    />
                    <span class="font-semibold text-white text-sm">{bucket.label}</span>
                    <span class="text-xs text-bambu-gray flex flex-wrap gap-x-3">
                      <span>{t('queue.itemCount', { count: agg.count })}</span>
                      {#if agg.time > 0}
                        <span>{formatDuration(agg.time)}</span>
                      {/if}
                      {#if agg.weight > 0}
                        <span>{formatWeight(agg.weight)}</span>
                      {/if}
                    </span>
                  </div>
                  <div
                    class="bg-bambu-dark/40 border border-t-0 border-bambu-dark-tertiary rounded-b-lg p-2 space-y-2"
                  >
                    {@render queueRows(bucket.rows)}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
          {#if dragBatch.length || multiDrag}
            <div
              class="fixed bottom-8 left-1/2 -translate-x-1/2 pointer-events-none z-50 flex items-center gap-3 px-3 py-2 bg-bambu-dark-secondary border-2 border-cyan-400 rounded-lg shadow-xl"
            >
              <Package class="w-4 h-4 text-cyan-700 dark:text-cyan-300" />
              <span class="text-sm text-white font-medium">
                {dragBatch.length
                  ? t('queue.dragGhost.batch', {
                      name: dragBatch[0].batch_name || t('queue.batch.defaultName'),
                      count: dragBatch.length,
                    })
                  : t('queue.dragGhost.multiCount', { count: selectedItems.length })}
              </span>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if editItem}
    <PrintModal
      onSuccess={queueRequest.refresh}
      mode="edit-queue-item"
      archiveId={editItem.archive_id ?? undefined}
      libraryFileId={editItem.library_file_id ?? undefined}
      archiveName={editItem.archive_name ||
        editItem.library_file_name ||
        `File #${editItem.archive_id || editItem.library_file_id}`}
      queueItem={editItem}
      onClose={() => (editItem = null)}
    />
  {/if}
  {#if requeueItem}
    <PrintModal
      onSuccess={queueRequest.refresh}
      mode="create"
      initialScheduleType="queue"
      archiveId={requeueItem.archive_id ?? undefined}
      libraryFileId={requeueItem.library_file_id ?? undefined}
      archiveName={requeueItem.archive_name ||
        requeueItem.library_file_name ||
        `File #${requeueItem.archive_id || requeueItem.library_file_id}`}
      onClose={() => (requeueItem = null)}
    />
  {/if}
  {#if filamentShortConfirm}
    <ConfirmModal
      title={t('queue.filamentShort.confirmTitle')}
      message={t('queue.filamentShort.confirmIntro') +
        '\n\n' +
        filamentShortConfirm.deficit
          .map((d) =>
            t('queue.filamentShort.lineItem', {
              slot: d.slot_id,
              required: Math.round(d.required_grams),
              remaining:
                d.remaining_grams == null ? t('queue.filamentShort.unknown') : Math.round(d.remaining_grams),
            }),
          )
          .join('\n')}
      confirmText={t('queue.filamentShort.printAnyway')}
      isLoading={startMutation.isPending}
      variant="warning"
      onConfirm={() => {
        if (filamentShortConfirm)
          startMutation.mutate({ id: filamentShortConfirm.itemId, skipFilamentCheck: true });
      }}
      onCancel={() => (filamentShortConfirm = null)}
    />
  {/if}
  {#if confirmAction}
    <ConfirmModal
      title={confirmAction.type === 'cancel'
        ? t('queue.confirm.cancelTitle')
        : confirmAction.type === 'stop'
          ? t('queue.confirm.stopTitle')
          : t('queue.confirm.removeTitle')}
      message={confirmAction.type === 'cancel'
        ? t('queue.confirm.cancelMessage', {
            name:
              confirmAction.item.archive_name ||
              confirmAction.item.library_file_name ||
              t('queue.confirm.thisPrint'),
          })
        : confirmAction.type === 'stop'
          ? t('queue.confirm.stopMessage', {
              name:
                confirmAction.item.archive_name ||
                confirmAction.item.library_file_name ||
                t('queue.confirm.thisPrint'),
            })
          : t('queue.confirm.removeMessage', {
              name:
                confirmAction.item.archive_name ||
                confirmAction.item.library_file_name ||
                t('queue.confirm.thisItem'),
            })}
      confirmText={confirmAction.type === 'cancel'
        ? t('queue.confirm.cancelButton')
        : confirmAction.type === 'stop'
          ? t('queue.confirm.stopButton')
          : t('common.remove')}
      variant="danger"
      onConfirm={() => {
        if (!confirmAction) return;
        if (confirmAction.type === 'cancel') {
          cancelMutation.mutate(confirmAction.item.id);
        } else if (confirmAction.type === 'stop') {
          stopMutation.mutate(confirmAction.item.id);
        } else {
          removeMutation.mutate(confirmAction.item.id);
        }
        confirmAction = null;
      }}
      onCancel={() => (confirmAction = null)}
    />
  {/if}
  {#if resumeConfirm}
    <ConfirmModal
      title={t('queue.resumeAfterFailure.confirmTitle')}
      message={t('queue.resumeAfterFailure.confirmMessage', {
        printer: resumeConfirm.printerName,
        count: resumeConfirm.skippedCount,
      })}
      confirmText={t('queue.resumeAfterFailure.button')}
      variant="warning"
      onConfirm={() => resumeConfirm && resumeAfterFailureMutation.mutate(resumeConfirm.printerId)}
      onCancel={() => (resumeConfirm = null)}
    />
  {/if}
  {#if showClearHistoryConfirm}
    <ConfirmModal
      title={t('queue.confirm.clearHistoryTitle')}
      message={t('queue.confirm.clearHistoryMessage', { count: historyItems.length })}
      confirmText={t('queue.clearHistory')}
      variant="danger"
      onConfirm={() => {
        clearHistoryMutation.mutate();
        showClearHistoryConfirm = false;
      }}
      onCancel={() => (showClearHistoryConfirm = false)}
    />
  {/if}
  {#if showBulkEditModal}
    <BulkEditModal
      selectedCount={selectedItems.length}
      printers={printers?.map((p) => ({ id: p.id, name: p.name, nozzle_count: p.nozzle_count })) || []}
      onSave={(data) => {
        if (Object.keys(data).length > 0) {
          bulkUpdateMutation.mutate({ item_ids: selectedItems, ...data });
        }
      }}
      onClose={() => (showBulkEditModal = false)}
      isSaving={bulkUpdateMutation.isPending}
      canControlPrinter={hasPermission('printers:control')}
      {t}
    />
  {/if}
  {#if groupBatchModal}
    <GroupBatchModal
      itemCount={selectedItems.length}
      isSaving={createBatchMutation.isPending}
      defaultName={(() => {
        // Suggest a name derived from the first selected item's source.
        const first = pendingItems.find((i) => selectedItems.includes(i.id));
        const raw = first?.archive_name || first?.library_file_name || '';
        const cleaned = raw.replace(/\.gcode\.3mf$/i, '').replace(/\.3mf$/i, '');
        return cleaned ? `${cleaned}` : t('queue.batch.defaultName');
      })()}
      onSave={(name) => createBatchMutation.mutate({ name, item_ids: selectedItems })}
      onClose={() => (groupBatchModal = false)}
      {t}
    />
  {/if}
  {#if ungroupBatchId !== null}
    <ConfirmModal
      title={t('queue.batch.ungroupConfirmTitle')}
      message={t('queue.batch.ungroupConfirmMessage')}
      confirmText={t('queue.batch.ungroup')}
      variant="warning"
      onConfirm={() => ungroupBatchId !== null && ungroupBatchMutation.mutate(ungroupBatchId)}
      onCancel={() => (ungroupBatchId = null)}
    />
  {/if}
</div>
