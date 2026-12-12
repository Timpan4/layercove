<script lang="ts">
  import Modal from '../../Modal.svelte';
  import { History, CheckCircle, XCircle, Loader2, Trash2, RefreshCw } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { parseUTCDate, formatTimeOnly, formatDateTime, type TimeFormat } from '../../../utils/date';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import LogEntry from './LogEntry.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface NotificationLogViewerProps {
    onClose: () => void;
  }

  let { onClose }: NotificationLogViewerProps = $props();

  let days = $state(7);

  let expandedId = $state.raw<number | null>(null);

  let showFailedOnly = $state(false);

  let showClearConfirm = $state(false);

  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsRequest.current);

  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');

  const logsRequest = createQuery(() => ({
    queryKey: ['notification-logs', days, showFailedOnly],
    queryFn: () =>
      api.getNotificationLogs({
        days,
        limit: 100,
        success: showFailedOnly ? false : undefined,
      }),
  }));
  const { data: logs, isLoading, refetch } = $derived(logsRequest.current);

  const statsRequest = createQuery(() => ({
    queryKey: ['notification-log-stats', days],
    queryFn: () => api.getNotificationLogStats(days),
  }));
  const { data: stats } = $derived(statsRequest.current);
  const isRefetching = $derived(logsRequest.current.isFetching || statsRequest.current.isFetching);
  function refresh() {
    void refetch();
    void statsRequest.current.refetch();
  }

  const clearMutation = mutation({
    mutationFn: () => api.clearNotificationLogs(30),
    onSuccess: (data) => {
      showClearConfirm = false;
      showToast(data.message, 'success');
      queryClient.invalidateQueries({ queryKey: ['notification-logs'] });
      queryClient.invalidateQueries({ queryKey: ['notification-log-stats'] });
    },
    onError: (error: Error) => {
      showToast(`Failed to clear logs: ${error.message}`, 'error');
    },
  });

  const formatDate = (dateStr: string) => {
    const date = parseUTCDate(dateStr);
    if (!date) return '';
    const now = new Date();
    const diff = now.getTime() - date.getTime();

    if (diff < 60000) return $t('notifications.justNow');
    if (diff < 3600000) return `${Math.floor(diff / 60000)}m ago`;
    if (diff < 86400000) return `${Math.floor(diff / 3600000)}h ago`;

    return date.toLocaleDateString() + ' ' + formatTimeOnly(date, timeFormat);
  };
</script>

<Modal label={$t('notifications.notificationLog')} close={onClose} class="max-w-3xl flex flex-col">
    <!-- Header -->
    <div class="p-4 border-b border-bambu-dark-tertiary flex items-center justify-between">
      <div class="flex items-center gap-3">
        <History class="w-5 h-5 text-bambu-green" />
        <h2 class="text-lg font-semibold text-white">{$t('notifications.notificationLog')}</h2>
      </div>
      <button
        onclick={onClose}
        aria-label={$t('common.close')}
        class="text-bambu-gray hover:text-white transition-colors"
      >
        &times;
      </button>
    </div>

    <!-- Stats Bar -->
    {#if stats}<div class="px-4 py-3 border-b border-bambu-dark-tertiary bg-bambu-dark/50">
        <div class="flex items-center gap-6 text-sm">
          <span class="text-bambu-gray">
            {days === 1 ? $t('notifications.last24Hours') : $t('notifications.statsSummary', { days })}
            <span class="text-white font-medium">{stats.total}</span>
            {$t('notifications.statsNotifications')}
          </span>
          <span class="flex items-center gap-1 text-bambu-green">
            <CheckCircle class="w-4 h-4" />
            {$t('notifications.statsSent', { count: stats.success_count })}
          </span>
          {#if stats.failure_count > 0}<span class="flex items-center gap-1 text-red-700 dark:text-red-400">
              <XCircle class="w-4 h-4" />
              {$t('notifications.statsFailed', { count: stats.failure_count })}
            </span>{/if}
        </div>
      </div>{/if}

    <!-- Filters -->
    <div class="px-4 py-3 border-b border-bambu-dark-tertiary flex flex-wrap items-center gap-4">
      <select
        value={days}
        onchange={(e) => (days = Number(e.currentTarget.value))}
        aria-label={$t('common.time')}
        class="px-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:ring-1 focus:ring-bambu-green"
      >
        <option value={1}>{$t('notifications.last24Hours')}</option>
        <option value={7}>{$t('notifications.last7Days')}</option>
        <option value={30}>{$t('notifications.last30Days')}</option>
        <option value={90}>{$t('notifications.last90Days')}</option>
      </select>

      <label class="flex items-center gap-2 text-sm text-bambu-gray cursor-pointer">
        <input
          type="checkbox"
          checked={showFailedOnly}
          onchange={(e) => (showFailedOnly = e.currentTarget.checked)}
          class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
        />
        {$t('notifications.showFailedOnly')}
      </label>

      <div class="flex-1"></div>

      <Button size="sm" variant="secondary" onclick={refresh} disabled={isRefetching}>
        {#if isRefetching}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw class="w-4 h-4" />{/if}
        {$t('notifications.refresh')}
      </Button>

      <Button
        size="sm"
        variant="secondary"
        onclick={() => (showClearConfirm = true)}
        disabled={clearMutation.isPending}
        class="text-red-700 dark:text-red-400 hover:text-red-800 dark:hover:text-red-300"
      >
        {#if clearMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Trash2
            class="w-4 h-4"
          />{/if}
        {$t('notifications.clearOld')}
      </Button>
    </div>

    <!-- Log List -->
    <div class="flex-1 overflow-y-auto p-4">
      {#if logsRequest.current.isError && !logsRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {logsRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => logsRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}<div class="flex justify-center py-12">
          <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
        </div>{:else}{#if logs && logs.length > 0}<div class="space-y-2">
            {#each logs as log (log.id)}
              <LogEntry
                {log}
                isExpanded={expandedId === log.id}
                onToggle={() => (expandedId = expandedId === log.id ? null : log.id)}
                {formatDate}
                formatFullDate={(dateStr) => formatDateTime(dateStr, timeFormat)}
              />
            {/each}
          </div>{:else}<div class="text-center py-12 text-bambu-gray">
            <History class="w-12 h-12 mx-auto mb-3 opacity-30" />
            <p class="text-sm">
              {showFailedOnly
                ? $t('notifications.noFailedNotifications')
                : $t('notifications.noNotificationsLogged')}
            </p>
          </div>{/if}{/if}
    </div>
</Modal>
{#if showClearConfirm}
    <ConfirmModal
      overlayZIndex="z-[110]"
      title={$t('settings.clearNotificationLogs')}
      message={$t('settings.clearLogsMessage')}
      confirmText={$t('settings.clearLogs')}
      variant="danger"
      isLoading={clearMutation.isPending}
      onConfirm={() => clearMutation.mutate()}
      onCancel={() => (showClearConfirm = false)}
    />{/if}
