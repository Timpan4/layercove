<script lang="ts">
  import QueueDispatchProgress from './QueueDispatchProgress.svelte';
  import { Clock, Calendar, ChevronRight } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { formatRelativeTime } from '../../../utils/date';
  import { filterCompatibleQueueItems } from '../../../utils/printer';
  import { createQuery } from './queries.svelte';
  import { t } from '../../i18n';

  interface PrinterQueueWidgetProps {
    printerId: number;
    printerModel?: string | null;
    loadedFilamentTypes?: Set<string>;
    loadedFilaments?: Set<string>;
    variant?: 'card' | 'panelExtension';
  }
  let {
    printerId,
    printerModel,
    loadedFilamentTypes,
    loadedFilaments,
    variant = 'card',
  }: PrinterQueueWidgetProps = $props();
  const queueQuery = createQuery(() => ({
    queryKey: ['queue', printerId, 'pending', printerModel],
    queryFn: () => api.getQueue(printerId, 'pending', printerModel || undefined),
    refetchInterval: (query) => (query.state.data?.some((item) => item.dispatch_progress) ? 5000 : 30000),
  }));
  const { data: queue } = $derived(queueQuery.current);
  const printingQuery = createQuery(() => ({
    queryKey: ['queue', printerId, 'printing'],
    queryFn: () => api.getQueue(printerId, 'printing'),
    refetchInterval: (query) => (query.state.data?.some((item) => item.dispatch_progress) ? 5000 : 30000),
  }));
  const { data: printing } = $derived(printingQuery.current);
  const dispatchingItem = $derived(
    printing?.find(
      (item) => item.printer_id === printerId && item.status === 'printing' && item.dispatch_progress,
    ),
  );
  const compatibleQueue = $derived(
    queue ? filterCompatibleQueueItems(queue, loadedFilamentTypes, loadedFilaments) : undefined,
  );
  const totalPending = $derived(compatibleQueue?.length || 0);
  const nextItem = $derived(dispatchingItem ?? compatibleQueue?.[0]);
  const followingCount = $derived(dispatchingItem ? totalPending : totalPending - 1);
  const linkClassName = $derived(
    variant === 'panelExtension'
      ? 'block mt-2 border-t border-bambu-dark-tertiary pt-2 pl-1 hover:opacity-90 transition-opacity'
      : 'block mb-3 p-3 bg-bambu-dark rounded-lg hover:bg-bambu-dark-tertiary transition-colors',
  );
</script>

{#if !(totalPending === 0 && !dispatchingItem)}<a href={'/queue'} class={linkClassName}>
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-3 min-w-0 flex-1">
        <Calendar class="w-5 h-5 text-yellow-600 dark:text-yellow-400 flex-shrink-0" />
        <div class="min-w-0 flex-1">
          <p class="text-xs text-bambu-gray">
            {nextItem?.dispatch_progress ? $t('queue.printDispatch') : $t('queue.nextInQueue')}
          </p>
          <p class="text-sm text-white truncate">
            {nextItem?.archive_name ||
              nextItem?.library_file_name ||
              `File #${nextItem?.archive_id || nextItem?.library_file_id}`}
          </p>
        </div>
      </div>
      <div class="flex items-center gap-2 flex-shrink-0">
        <span class="text-xs text-bambu-gray flex items-center gap-1">
          <Clock class="w-3 h-3" />
          {nextItem?.scheduled_time
            ? formatRelativeTime(nextItem.scheduled_time, 'system', $t)
            : $t('time.waiting')}
        </span>
        {#if followingCount > 0}<span
            class="text-xs px-1.5 py-0.5 bg-yellow-100 dark:bg-yellow-400/20 text-yellow-700 dark:text-yellow-400 rounded"
          >
            +{followingCount}
          </span>{/if}
        <ChevronRight class="w-4 h-4 text-bambu-gray" />
      </div>
    </div>
    {#if nextItem?.dispatch_progress}<QueueDispatchProgress progress={nextItem.dispatch_progress} />{/if}
  </a>{/if}
