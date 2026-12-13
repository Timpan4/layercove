<script lang="ts">
  import { CheckCircle, XCircle, ChevronDown, ChevronUp } from '@lucide/svelte';
  import { type NotificationLogEntry } from '../../../api/client';
  import { t } from '../../i18n';

  const EVENT_COLORS: Record<string, string> = {
    print_start: 'text-blue-700 dark:text-blue-400',
    print_complete: 'text-bambu-green',
    print_failed: 'text-red-700 dark:text-red-400',
    print_stopped: 'text-orange-700 dark:text-orange-400',
    print_progress: 'text-yellow-700 dark:text-yellow-400',
    printer_offline: 'text-gray-400',
    printer_error: 'text-rose-700 dark:text-rose-400',
    filament_low: 'text-cyan-700 dark:text-cyan-400',
    maintenance_due: 'text-purple-700 dark:text-purple-400',
    test: 'text-bambu-gray',
  };

  let {
    log,
    isExpanded,
    onToggle,
    formatDate,
    formatFullDate,
  }: {
    log: NotificationLogEntry;
    isExpanded: boolean;
    onToggle: () => void;
    formatDate: (date: string) => string;
    formatFullDate: (date: string) => string;
  } = $props();
</script>

<div
  class={`border rounded-lg overflow-hidden transition-colors ${
    log.success ? 'border-bambu-dark-tertiary bg-bambu-dark/30' : 'border-red-500/30 bg-red-500/5'
  }`}
>
  <button
    class="w-full px-3 py-2 flex items-center gap-3 text-left hover:bg-bambu-dark/50 transition-colors"
    onclick={onToggle}
  >
    {#if log.success}<CheckCircle class="w-4 h-4 text-bambu-green shrink-0" />{:else}<XCircle
        class="w-4 h-4 text-red-600 dark:text-red-400 shrink-0"
      />{/if}

    <span class={`text-xs font-medium ${EVENT_COLORS[log.event_type] || 'text-bambu-gray'}`}>
      {$t(`notifications.eventTypes.${log.event_type}`, log.event_type)}
    </span>

    <span class="text-sm text-white truncate flex-1">
      {log.provider_name || $t('notifications.unknownProvider')}
    </span>

    {#if log.printer_name}<span class="text-xs text-bambu-gray">
        {log.printer_name}
      </span>{/if}

    <span class="text-xs text-bambu-gray shrink-0">
      {formatDate(log.created_at)}
    </span>

    {#if isExpanded}<ChevronUp class="w-4 h-4 text-bambu-gray shrink-0" />{:else}<ChevronDown
        class="w-4 h-4 text-bambu-gray shrink-0"
      />{/if}
  </button>

  {#if isExpanded}<div class="px-3 py-2 border-t border-bambu-dark-tertiary bg-bambu-dark/20 space-y-2">
      <div>
        <p class="text-xs text-bambu-gray mb-1">{$t('notifications.logTitle')}</p>
        <p class="text-sm text-white">{log.title}</p>
      </div>
      <div>
        <p class="text-xs text-bambu-gray mb-1">{$t('notifications.logMessage')}</p>
        <p class="text-sm text-white whitespace-pre-wrap">{log.message}</p>
      </div>
      {#if !log.success && log.error_message}<div>
          <p class="text-xs text-red-700 dark:text-red-400 mb-1">{$t('notifications.logError')}</p>
          <p class="text-sm text-red-700 dark:text-red-300">{log.error_message}</p>
        </div>{/if}
      <div class="flex gap-4 text-xs text-bambu-gray pt-1">
        <span>{$t('notifications.logProvider', { type: log.provider_type })}</span>
        <span>{$t('notifications.logTime', { time: formatFullDate(log.created_at) })}</span>
      </div>
    </div>{/if}
</div>
