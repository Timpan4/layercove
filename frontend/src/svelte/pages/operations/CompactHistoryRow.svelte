<script lang="ts">
  import {
    CheckCircle,
    XCircle,
    SkipForward,
    Ban,
    RefreshCw,
    Trash2,
    Printer,
    Timer,
    Layers,
    User,
    AlertCircle,
    Weight,
  } from '@lucide/svelte';
  import { api, type PrintQueueItem, type Permission } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { type TimeFormat, formatDuration, formatRelativeTime } from '../../../utils/date';

  const STATUS_CONFIG = {
    completed: {
      icon: CheckCircle,
      color: 'text-emerald-600 dark:text-emerald-400',
      border: 'border-l-emerald-500',
    },
    failed: { icon: XCircle, color: 'text-red-600 dark:text-red-400', border: 'border-l-red-500' },
    skipped: { icon: SkipForward, color: 'text-orange-600 dark:text-orange-400', border: 'border-l-gray-500' },
    cancelled: { icon: Ban, color: 'text-gray-400', border: 'border-l-gray-500' },
  } as const;

  /** Bambu encodes "no filament" as transparent/zeroed RGBA. The slicer's
   *  filament_color is a hex string like "RRGGBBAA" or "RRGGBB"; treat all-zero
   *  / unparsable as no swatch. */
  function normalizeFilamentColor(raw: string | null | undefined): string | null {
    if (!raw) return null;
    const clean = raw.startsWith('#') ? raw.slice(1) : raw;
    if (/^0{6,8}$/.test(clean)) return null;
    if (!/^[0-9a-fA-F]{6,8}$/.test(clean)) return null;
    return `#${clean.slice(0, 6)}`;
  }
  let {
    item,
    onRequeue,
    onRemove,
    timeFormat = 'system',
    hasPermission,
    canModify,
    t,
  }: {
    item: PrintQueueItem;
    onRequeue: () => void;
    onRemove: () => void;
    timeFormat?: TimeFormat;
    hasPermission: (permission: Permission) => boolean;
    canModify: (resource: 'queue', action: 'update' | 'delete', createdById: number | null | undefined) => boolean;
    t: (key: string, options?: Record<string, unknown>) => string;
  } = $props();
  const config = $derived(STATUS_CONFIG[item.status as keyof typeof STATUS_CONFIG] || STATUS_CONFIG.cancelled);
  const StatusIcon = $derived(config.icon);
  const displayName = $derived(
    item.archive_name || item.library_file_name || `File #${item.archive_id || item.library_file_id}`,
  );
  const thumbnailUrl = $derived(
    item.archive_thumbnail
      ? api.getArchiveThumbnail(item.archive_id!)
      : item.library_file_thumbnail
        ? api.getLibraryFileThumbnailUrl(item.library_file_id!)
        : null,
  );
  const completedTime = $derived(item.completed_at || item.created_at);
  const filamentColor = $derived(normalizeFilamentColor(item.filament_color));
  const filamentMass = $derived(item.filament_used_grams ? Math.round(item.filament_used_grams) : null);
  const showErrorMessage = $derived(
    !!item.error_message && (item.status === 'failed' || item.status === 'skipped'),
  );
</script>

<div
  class={`px-3 py-2 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary border-l-[3px] ${config.border}`}
>
  <div class="flex flex-wrap items-center gap-2 sm:gap-3">
    <StatusIcon class={`w-4 h-4 shrink-0 ${config.color}`} />
    <div class="relative shrink-0 history-thumb-hover">
      <div class="w-8 h-8 bg-bambu-dark rounded overflow-hidden">
        {#if thumbnailUrl}
          <img src={thumbnailUrl} alt="" class="w-full h-full object-cover" />
        {:else}
          <div class="w-full h-full flex items-center justify-center text-bambu-gray">
            <Layers class="w-4 h-4" />
          </div>
        {/if}
      </div>
      {#if thumbnailUrl}
        <div
          class="history-thumb-preview absolute z-[60] left-full top-0 ml-2 w-48 h-48 pointer-events-none opacity-0 transition-opacity"
        >
          <img
            src={thumbnailUrl}
            alt=""
            class="w-full h-full object-cover rounded-lg shadow-2xl border-2 border-bambu-dark-tertiary bg-bambu-dark"
          />
        </div>
      {/if}
    </div>
    <details class="group min-w-0 flex-1 open:order-last open:basis-full">
      <summary
        class="list-item list-inside cursor-pointer text-sm text-white font-medium truncate group-open:whitespace-normal group-open:overflow-visible group-open:text-clip [overflow-wrap:anywhere] rounded focus-visible:outline-2 focus-visible:outline-bambu-green"
      >
        {displayName}
      </summary>
    </details>
    <span class="text-xs text-bambu-gray shrink-0" title={completedTime ?? undefined}>
      {formatRelativeTime(completedTime, timeFormat, t)}
    </span>
    <div class="flex items-center gap-0.5 shrink-0">
      <Button
        variant="ghost"
        size="sm"
        onclick={onRequeue}
        disabled={!hasPermission('queue:create')}
        title={!hasPermission('queue:create') ? t('queue.permissions.noRequeue') : t('queue.actions.requeue')}
        class="text-bambu-green hover:text-bambu-green/80 hover:bg-bambu-green/10 p-1.5"
      >
        <RefreshCw class="w-3.5 h-3.5" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={onRemove}
        disabled={!canModify('queue', 'delete', item.created_by_id)}
        title={!canModify('queue', 'delete', item.created_by_id)
          ? t('queue.permissions.noRemove')
          : t('common.remove')}
        class="p-1.5"
      >
        <Trash2 class="w-3.5 h-3.5" />
      </Button>
    </div>
  </div>
  <div class="mt-1 ml-[3.25rem] flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-bambu-gray">
    <span class="text-bambu-gray-light">{t(`queue.status.${item.status}`)}</span>
    {#if item.printer_name}
      <span class="flex items-center gap-1 shrink-0">
        <Printer class="w-3 h-3" />
        <span class="truncate max-w-[100px] sm:max-w-[140px]">{item.printer_name}</span>
      </span>
    {/if}
    {#if filamentColor || filamentMass}
      <span class="flex items-center gap-1 shrink-0">
        {#if filamentColor}
          <span
            class="inline-block w-2.5 h-2.5 rounded-full border border-white/15"
            style:background-color={filamentColor}
            aria-hidden="true"
          ></span>
        {:else}
          <Weight class="w-3 h-3" />
        {/if}
        <span class="truncate">
          {#if filamentMass}
            {`${filamentMass}g`}
          {/if}
          {#if filamentMass && item.filament_type}
            {` ${item.filament_type}`}
          {/if}
          {!filamentMass && item.filament_type ? item.filament_type : null}
        </span>
      </span>
    {/if}
    {#if item.print_time_seconds}
      <span class="flex items-center gap-1 shrink-0">
        <Timer class="w-3 h-3" />
        {formatDuration(item.print_time_seconds)}
      </span>
    {/if}
    {#if item.created_by_username ?? item.started_by_username}
      <span
        class="flex items-center gap-1 shrink-0"
        title={t('queue.addedBy', { name: item.created_by_username ?? item.started_by_username })}
      >
        <User class="w-3 h-3" />
        <span class="truncate max-w-[120px]">{item.created_by_username ?? item.started_by_username}</span>
      </span>
    {/if}
  </div>
  {#if showErrorMessage}
    <div class="mt-1 ml-[3.25rem] flex items-start gap-1 text-xs text-red-700 dark:text-red-400">
      <AlertCircle class="w-3 h-3 mt-0.5 shrink-0" />
      <span class="break-words">{item.error_message}</span>
    </div>
  {/if}
</div>
