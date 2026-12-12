<script lang="ts">
  import { Clock, Play, X, CheckCircle, XCircle, SkipForward, Pause } from '@lucide/svelte';
  import { type PrintQueueItem } from '../../../api/client';
  import { isActivePrinterState } from './queue';

  let {
    status,
    waitingReason,
    printerState,
    t,
  }: {
    status: PrintQueueItem['status'];
    waitingReason?: string | null;
    printerState?: string | null;
    t: (key: string) => string;
  } = $props();
  const config = $derived({
    pending: {
      icon: Clock,
      color: 'text-status-warning bg-status-warning/10 border-status-warning/20',
      label: t('queue.status.pending'),
    },
    printing: {
      icon: Play,
      color:
        'text-blue-700 dark:text-blue-400 bg-blue-50 dark:bg-blue-400/10 border-blue-200 dark:border-blue-400/20',
      label: t(isActivePrinterState(printerState) ? 'queue.status.printing' : 'queue.dispatch.awaitingPrinter'),
    },
    completed: {
      icon: CheckCircle,
      color: 'text-status-ok bg-status-ok/10 border-status-ok/20',
      label: t('queue.status.completed'),
    },
    failed: {
      icon: XCircle,
      color: 'text-status-error bg-status-error/10 border-status-error/20',
      label: t('queue.status.failed'),
    },
    skipped: {
      icon: SkipForward,
      color:
        'text-orange-700 dark:text-orange-400 bg-orange-50 dark:bg-orange-400/10 border-orange-200 dark:border-orange-400/20',
      label: t('queue.status.skipped'),
    },
    cancelled: {
      icon: X,
      color: 'text-gray-400 bg-gray-400/10 border-gray-400/20',
      label: t('queue.status.cancelled'),
    },
  });
  const { icon: Icon, color, label } = $derived(config[status]);
</script>

{#if status === 'pending' && waitingReason}
  <span
    class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border text-purple-700 dark:text-purple-400 bg-purple-50 dark:bg-purple-400/10 border-purple-200 dark:border-purple-400/20"
  >
    <Clock class="w-3.5 h-3.5" />
    {t('queue.status.waiting')}
  </span>
{:else if status === 'printing' && ['pause', 'paused'].includes(printerState?.toLowerCase() ?? '')}
  <span
    class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border text-yellow-700 dark:text-yellow-400 bg-yellow-50 dark:bg-yellow-400/10 border-yellow-200 dark:border-yellow-400/20"
  >
    <Pause class="w-3.5 h-3.5" />
    {t('queue.status.paused')}
  </span>
{:else}
  <span class={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border ${color}`}>
    <Icon class="w-3.5 h-3.5" />
    {label}
  </span>
{/if}
