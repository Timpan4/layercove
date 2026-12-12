<script lang="ts">
  import {
    Clock,
    Play,
    X,
    AlertCircle,
    Printer,
    GripVertical,
    ExternalLink,
    Power,
    StopCircle,
    Pencil,
    Timer,
    Layers,
    Hand,
    Check,
    User,
    Weight,
    Code,
  } from '@lucide/svelte';
  import { api, type PrintQueueItem, type Permission } from '../../../api/client';
  import { resource } from './requests.svelte';
  import StatusBadge from './StatusBadge.svelte';
  import QueueDispatchProgress from './QueueDispatchProgress.svelte';
  import Button from '../../Button.svelte';
  import { getQueueDrag } from './queueDrag.svelte';
  import { getBedTypeInfo } from '../../../utils/bedType';
  import {
    type TimeFormat,
    formatETA,
    formatDuration,
    formatRelativeTime,
    parseUTCDate,
  } from '../../../utils/date';
  import { isActivePrinterState, formatWeight } from './queue';

  let {
    item,
    onEdit,
    onCancel,
    onStop,
    onStart,
    timeFormat = 'system',
    isSelected = false,
    onToggleSelect,
    hasPermission,
    canModify,
    status,
    t,
  }: {
    item: PrintQueueItem;
    onEdit: () => void;
    onCancel: () => void;
    onStop: () => void;
    onStart: () => void;
    timeFormat?: TimeFormat;
    isSelected?: boolean;
    onToggleSelect: () => void;
    hasPermission: (permission: Permission) => boolean;
    canModify: (resource: 'queue', action: 'update' | 'delete', createdById: number | null | undefined) => boolean;
    status?: Awaited<ReturnType<typeof api.getPrinterStatus>>;
    t: (key: string, options?: Record<string, unknown>) => string;
  } = $props();
  const bed = $derived(getBedTypeInfo(item.bed_type));
  const archiveId = $derived(item.archive_id);
  const libraryId = $derived(item.library_file_id);
  const deleted = $derived(item.archive_deleted);
  const platesRequest = resource(async () => {
    if (archiveId && !deleted) return api.getArchivePlates(archiveId);
    if (!archiveId && libraryId) return api.getLibraryFilePlates(libraryId);
  });
  const platesData = $derived(platesRequest.data);
  const plates = $derived(platesData?.plates ?? []);
  const canReorder = $derived(hasPermission('queue:reorder'));
  const drag = getQueueDrag();
  const dragId = $derived(item.id);
  const isDragging = $derived(drag.active === dragId);
  const isPrinting = $derived(item.status === 'printing');
  const isPending = $derived(item.status === 'pending');
</script>

<div
  {...drag.target(dragId)}
  class:ring-2={drag.over === dragId}
  class:ring-bambu-green={drag.over === dragId}
  class={`
        group relative bg-bambu-dark-secondary rounded-xl border transition-all duration-200
        border-l-[3px] ${
          isPrinting
            ? 'border-l-blue-500'
            : isPending
              ? 'border-l-yellow-500'
              : item.status === 'completed'
                ? 'border-l-emerald-500'
                : item.status === 'failed'
                  ? 'border-l-red-500'
                  : 'border-l-gray-500'
        }
        ${isDragging ? 'opacity-50 scale-[1.02] shadow-xl z-50' : ''}
        ${isPrinting ? 'border-blue-500/30 bg-gradient-to-r from-blue-500/5 to-transparent' : ''}
        ${isSelected && isPending ? 'sm:border-bambu-dark-tertiary border-bambu-green/40' : ''}
        ${!isSelected && !isPrinting ? 'border-bambu-dark-tertiary hover:border-bambu-dark-tertiary/80' : ''}
        ${isPending ? 'sm:cursor-default' : ''}
      `}
>
  {#if isPending}
    <button
      class="absolute inset-0 w-full sm:hidden"
      aria-label={item.archive_name || item.library_file_name || t('queue.bulkEdit.selectAll')}
      aria-pressed={isSelected}
      onclick={onToggleSelect}
    ></button>
  {/if}
  {#if isPending && isSelected}
    <div class="sm:hidden absolute left-0 top-3 bottom-3 w-1 rounded-full bg-bambu-green"></div>
  {/if}
  <div class="flex items-start sm:items-center gap-2 sm:gap-4 p-3 sm:p-4">
    {#if isPending}
      <button
        aria-label={item.archive_name || item.library_file_name || t('queue.bulkEdit.selectAll')}
        aria-pressed={isSelected}
        onclick={(e) => {
          e.stopPropagation();
          onToggleSelect();
        }}
        class={`hidden sm:flex items-center justify-center w-6 h-6 rounded border transition-colors shrink-0 ${
          isSelected
            ? 'bg-bambu-green border-bambu-green text-white'
            : 'border-white/30 bg-black/30 hover:border-bambu-green/50'
        }`}
      >
        {#if isSelected}
          <Check class="w-4 h-4" />
        {/if}
      </button>
    {/if}
    {#if isPending && canReorder}
      <button
        {...drag.handle(dragId)}
        aria-label={t('queue.dragToReorder')}
        class="hidden sm:flex items-center justify-center w-8 h-8 rounded-lg bg-bambu-dark cursor-grab active:cursor-grabbing hover:bg-bambu-dark-tertiary transition-colors touch-manipulation shrink-0"
      >
        <GripVertical class="w-4 h-4 text-bambu-gray" />
      </button>
    {:else}
      <div class="hidden sm:block w-8 shrink-0"></div>
    {/if}
    <div class="w-10 h-10 sm:w-14 sm:h-14 flex-shrink-0 bg-bambu-dark rounded-lg overflow-hidden">
      {#if item.archive_thumbnail && item.archive_id != null}
        <img
          src={item.plate_id != null
            ? api.getArchivePlateThumbnail(item.archive_id, item.plate_id)
            : api.getArchiveThumbnail(item.archive_id)}
          alt=""
          class="w-full h-full object-cover"
        />
      {:else}
        {#if item.library_file_thumbnail && item.library_file_id != null}
          <img
            src={item.plate_id != null
              ? api.getLibraryFilePlateThumbnail(item.library_file_id, item.plate_id)
              : api.getLibraryFileThumbnailUrl(item.library_file_id)}
            alt=""
            class="w-full h-full object-cover"
          />
        {:else}
          <div class="w-full h-full flex items-center justify-center text-bambu-gray">
            <Layers class="w-5 h-5 sm:w-6 sm:h-6" />
          </div>
        {/if}
      {/if}
    </div>
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2 mb-1">
        <p class="text-sm sm:text-base text-white font-medium truncate">
          {item.archive_name || item.library_file_name || `File #${item.archive_id || item.library_file_id}`}
          {#if (platesData?.is_multi_plate ?? false) && item.plate_id !== undefined && item.plate_id !== null}
            {` • ${plates.find((plate) => plate.index === item.plate_id)?.name || t('queue.plateNumber', { index: item.plate_id })}`}
          {/if}
        </p>
        {#if item.archive_id}
          <a
            href={`/archives?highlight=${item.archive_id}`}
            class="relative text-bambu-gray hover:text-bambu-green transition-colors flex-shrink-0"
            title={t('queue.viewArchive')}
          >
            <ExternalLink class="w-3.5 h-3.5" />
          </a>
        {:else}
          {#if item.library_file_id}
            <a
              href={`/files?highlight=${item.library_file_id}`}
              class="relative text-bambu-gray hover:text-bambu-green transition-colors flex-shrink-0"
              title={t('queue.viewInFileManager')}
            >
              <ExternalLink class="w-3.5 h-3.5" />
            </a>
          {/if}
        {/if}
        {#if item.batch_name}
          <span
            class="flex-shrink-0 px-1.5 py-0.5 text-[10px] sm:text-xs bg-cyan-100 dark:bg-cyan-500/20 text-cyan-700 dark:text-cyan-300 rounded border border-cyan-300 dark:border-cyan-500/30"
          >
            {item.batch_name}
          </span>
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs sm:text-sm text-bambu-gray">
        <span
          class={`flex items-center gap-1 sm:gap-1.5 ${item.printer_id === null && !item.target_model ? 'text-orange-700 dark:text-orange-400' : ''} ${item.target_model && !item.printer_id ? 'text-blue-700 dark:text-blue-400' : ''}`}
        >
          <Printer class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
          <span class="truncate max-w-[120px] sm:max-w-none">
            {#if item.target_model && !item.printer_id}
              {`${t('queue.filter.any')} ${item.target_model}${item.target_location ? ` @ ${item.target_location}` : ''}${item.required_filament_types?.length ? ` (${item.required_filament_types.join(', ')})` : ''}`}
            {:else}
              {item.printer_id === null
                ? t('queue.filter.unassigned')
                : item.printer_name || `${t('common.printer')} #${item.printer_id}`}
            {/if}
          </span>
        </span>
        {#if item.print_time_seconds}
          <span class="flex items-center gap-1 sm:gap-1.5">
            <Timer class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
            {formatDuration(item.print_time_seconds)}
          </span>
        {/if}
        {#if item.filament_used_grams}
          <span class="flex items-center gap-1 sm:gap-1.5">
            <Weight class="w-3 h-3 sm:w-3.5 sm:h-3.5" />
            {formatWeight(item.filament_used_grams)}
          </span>
        {/if}
        {#if bed}
          <span class="flex items-center gap-1 sm:gap-1.5" title={bed.label}>
            <img src={bed.icon} alt="" class="w-3.5 h-3.5 sm:w-4 sm:h-4 object-contain" />
            <span class="truncate max-w-[120px]">{bed.label}</span>
          </span>
        {/if}
        {#if item.created_by_username ?? item.started_by_username}
          <span
            class="hidden sm:flex items-center gap-1.5"
            title={t('queue.addedBy', { name: item.created_by_username ?? item.started_by_username })}
          >
            <User class="w-3.5 h-3.5" />
            {item.created_by_username ?? item.started_by_username}
          </span>
        {/if}
        {#if isPending && !item.manual_start}
          <span class="flex items-center gap-1.5">
            <Clock class="w-3.5 h-3.5" />
            {item.scheduled_time
              ? (parseUTCDate(item.scheduled_time)?.getTime() ?? 0) - Date.now() < -60000
                ? (t?.('queue.time.overdue') ?? 'Overdue')
                : formatRelativeTime(item.scheduled_time, timeFormat, t)
              : (t?.('queue.time.asap') ?? 'ASAP')}
          </span>
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-1.5 sm:gap-2 mt-1.5 sm:mt-2">
        {#if item.manual_start}
          <span
            class="text-[10px] sm:text-xs px-1.5 sm:px-2 py-0.5 bg-purple-50 dark:bg-purple-500/10 text-purple-700 dark:text-purple-400 rounded-full border border-purple-200 dark:border-purple-500/20 flex items-center gap-1"
          >
            <Hand class="w-2.5 h-2.5 sm:w-3 sm:h-3" />
            {t('queue.badges.staged')}
          </span>
        {/if}
        {#if item.require_previous_success}
          <span
            class="text-[10px] sm:text-xs px-1.5 sm:px-2 py-0.5 bg-orange-50 dark:bg-orange-500/10 text-orange-700 dark:text-orange-400 rounded-full border border-orange-200 dark:border-orange-500/20"
          >
            {t('queue.badges.requiresPrevious')}
          </span>
        {/if}
        {#if item.auto_off_after}
          <span
            class="text-[10px] sm:text-xs px-1.5 sm:px-2 py-0.5 bg-blue-50 dark:bg-blue-500/10 text-blue-700 dark:text-blue-400 rounded-full border border-blue-200 dark:border-blue-500/20 flex items-center gap-1"
          >
            <Power class="w-2.5 h-2.5 sm:w-3 sm:h-3" />
            {t('queue.badges.autoPowerOff')}
          </span>
        {/if}
        {#if item.gcode_injection}
          <span
            class="text-[10px] sm:text-xs px-1.5 sm:px-2 py-0.5 bg-emerald-50 dark:bg-emerald-500/10 text-emerald-700 dark:text-emerald-400 rounded-full border border-emerald-200 dark:border-emerald-500/20 flex items-center gap-1"
          >
            <Code class="w-2.5 h-2.5 sm:w-3 sm:h-3" />
            {t('queue.badges.gcodeInjection')}
          </span>
        {/if}
      </div>
      {#if item.dispatch_progress}
        <QueueDispatchProgress progress={item.dispatch_progress} />
      {/if}
      {#if isPrinting && !item.dispatch_progress && status && isActivePrinterState(status.state)}
        {@const progress = status.progress || 0}
        {@const remaining = status.remaining_time}
        {@const layerNum = status.layer_num}
        {@const totalLayers = status.total_layers}
        <div class="mt-2 sm:mt-3">
          <div class="flex items-center justify-between text-xs sm:text-sm">
            <div class="flex-1 bg-bambu-dark-tertiary rounded-full h-1.5 sm:h-2 mr-3">
              <div
                class="bg-bambu-green h-1.5 sm:h-2 rounded-full transition-all"
                style:width={`${progress}%`}
              ></div>
            </div>
            <span class="text-white">
              {Math.round(progress)}%
            </span>
          </div>
          <div
            class="flex flex-wrap items-center gap-2 sm:gap-3 mt-1.5 sm:mt-2 text-[10px] sm:text-xs text-bambu-gray"
          >
            {#if remaining != null && remaining > 0}
              <span class="flex items-center gap-1">
                <Clock class="w-3 h-3" />
                {formatDuration(remaining * 60)}
              </span>
              <span class="text-bambu-green font-medium" title={t('printers.estimatedCompletion')}>
                ETA
                {formatETA(remaining, timeFormat, t)}
              </span>
            {/if}
            {#if layerNum != null && totalLayers != null && totalLayers > 0}
              <span class="flex items-center gap-1">
                <Layers class="w-3 h-3" />
                {layerNum}/{totalLayers}
              </span>
            {/if}
          </div>
        </div>
      {/if}
      {#if item.waiting_reason && item.status === 'pending'}
        <p
          class="text-[10px] sm:text-xs text-purple-700 dark:text-purple-400 mt-1.5 sm:mt-2 flex items-start gap-1"
        >
          <AlertCircle class="w-3 h-3 mt-0.5 flex-shrink-0" />
          <span>{item.waiting_reason}</span>
        </p>
      {/if}
      {#if item.filament_short && item.status === 'pending'}
        <p
          class="text-[10px] sm:text-xs text-yellow-700 dark:text-yellow-400 mt-1.5 sm:mt-2 flex items-start gap-1"
          title={t('queue.filamentShort.rowTooltip')}
        >
          <AlertCircle class="w-3 h-3 mt-0.5 flex-shrink-0" />
          <span>{t('queue.filamentShort.rowBadge')}</span>
        </p>
      {/if}
      {#if item.error_message}
        <p class="text-[10px] sm:text-xs text-red-700 dark:text-red-400 mt-1.5 sm:mt-2 flex items-center gap-1">
          <AlertCircle class="w-3 h-3" />
          {item.error_message}
        </p>
      {/if}
    </div>
    <div class="relative flex flex-col sm:flex-row items-end sm:items-center gap-2 sm:gap-1 shrink-0">
      {#if !item.dispatch_progress}
        <StatusBadge status={item.status} waitingReason={item.waiting_reason} printerState={status?.state} {t} />
      {/if}
      <div class="flex items-center gap-0.5 sm:gap-1">
        {#if isPrinting}
          <Button
            variant="ghost"
            size="sm"
            onclick={onStop}
            disabled={!canModify('queue', 'update', item.created_by_id)}
            title={!canModify('queue', 'update', item.created_by_id)
              ? t('queue.permissions.noStopPrint')
              : t('queue.actions.stopPrint')}
            class="text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 p-1.5 sm:p-2"
          >
            <StopCircle class="w-4 h-4" />
          </Button>
        {/if}
        {#if isPending}
          {#if item.manual_start}
            <Button
              variant="ghost"
              size="sm"
              onclick={onStart}
              disabled={!canModify('queue', 'update', item.created_by_id)}
              title={!canModify('queue', 'update', item.created_by_id)
                ? t('queue.permissions.noStartPrint')
                : t('queue.actions.startPrint')}
              class="text-bambu-green hover:text-bambu-green-light hover:bg-bambu-green/10 p-1.5 sm:p-2"
            >
              <Play class="w-4 h-4" />
            </Button>
          {/if}
          <Button
            variant="ghost"
            size="sm"
            onclick={onEdit}
            disabled={!canModify('queue', 'update', item.created_by_id)}
            title={!canModify('queue', 'update', item.created_by_id)
              ? t('queue.permissions.noEdit')
              : t('common.edit')}
            class="p-1.5 sm:p-2"
          >
            <Pencil class="w-4 h-4" />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onclick={onCancel}
            disabled={!canModify('queue', 'delete', item.created_by_id)}
            title={!canModify('queue', 'delete', item.created_by_id)
              ? t('queue.permissions.noCancel')
              : t('common.cancel')}
            class="text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 hover:bg-red-50 dark:hover:bg-red-500/10 p-1.5 sm:p-2"
          >
            <X class="w-4 h-4" />
          </Button>
        {/if}
      </div>
    </div>
  </div>
</div>
