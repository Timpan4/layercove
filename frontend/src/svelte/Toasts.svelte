<script lang="ts">
  import { onMount } from 'svelte';
  import {
    CircleAlert,
    CircleCheck,
    ChevronDown,
    ChevronUp,
    Info,
    LoaderCircle,
    X,
    CircleX,
  } from '@lucide/svelte';
  import { formatFileSize } from '../utils/file';
  import { t } from './i18n';
  import { toasts, dismissToast, listenToasts } from './toast.svelte';

  let { suppressed = false } = $props();
  let collapsed = $state(false);
  const icons = {
    success: [CircleCheck, 'text-green-400'],
    error: [CircleX, 'text-red-400'],
    warning: [CircleAlert, 'text-yellow-400'],
    info: [Info, 'text-blue-400'],
    loading: [LoaderCircle, 'text-bambu-green animate-spin'],
  } as const;
  const bgColors = {
    success: 'bg-green-500/10 border-green-500/30',
    error: 'bg-red-500/10 border-red-500/30',
    warning: 'bg-yellow-500/10 border-yellow-500/30',
    info: 'bg-blue-500/10 border-blue-500/30',
    loading: 'bg-bambu-green/10 border-bambu-green/30',
  };
  const bars = { processing: 'bg-bambu-green', completed: 'bg-green-500', failed: 'bg-red-500' };
  onMount(listenToasts);
</script>

<div
  aria-live="polite"
  class={[
    'fixed bottom-4 right-20 z-[60] flex flex-col items-end gap-2 max-w-[calc(100vw-6rem)]',
    suppressed && 'hidden',
  ]}
>
  {#each toasts as toast (toast.id)}
    {@const data = toast.dispatchData}
    {@const [Icon, color] = icons[toast.type]}
    <div
      role={toast.type === 'error' ? 'alert' : 'status'}
      data-testid={data ? 'dispatch-toast-wrapper' : undefined}
      class={[
        'rounded-lg border shadow-lg backdrop-blur-sm animate-slide-in max-w-full',
        bgColors[toast.type],
        data ? 'w-[420px] p-3' : 'flex items-center gap-3 px-4 py-3',
      ]}
    >
      {#if data}
        <div class="flex items-start justify-between gap-3">
          <div class="flex items-start gap-2">
            <Icon class={['w-5 h-5', color]} />
            <div>
              <p class="text-white text-sm font-medium">{$t('dispatchToast.startingPrints')}</p>
              <p class="text-xs text-bambu-gray mt-0.5">
                {$t('dispatchToast.progressSummary', {
                  complete: data.completed + data.failed,
                  total: data.total,
                  processing: data.processing,
                })}
              </p>
            </div>
          </div>
          <div class="flex items-center gap-1">
            <button
              onclick={() => (collapsed = !collapsed)}
              class="text-bambu-gray hover:text-white transition-colors"
              aria-expanded={!collapsed}
              aria-label={$t(collapsed ? 'dispatchToast.expandDetails' : 'dispatchToast.collapseDetails')}
              data-testid="dispatch-toast-collapse"
            >
              {#if collapsed}<ChevronUp class="w-4 h-4" />{:else}<ChevronDown class="w-4 h-4" />{/if}
            </button>
            <button
              onclick={() => dismissToast(toast.id)}
              aria-label={$t('dispatchToast.dismiss')}
              data-testid="dispatch-toast-dismiss"
              class="text-bambu-gray hover:text-white transition-colors"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </div>
        {#if !collapsed}
          <div class="mt-3 space-y-2 max-h-64 overflow-y-auto pr-1">
            {#each data.jobs as job (job.jobId)}
              {@const waiting = job.status === 'processing' && job.stage === 'awaiting_printer'}
              {@const progress =
                job.status === 'processing' ? Math.min(100, Math.max(0, job.uploadProgressPct ?? 0)) : 100}
              <div
                class="rounded border border-white/10 bg-black/15 p-2"
                data-testid={'dispatch-toast-job-' + job.jobId}
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-xs text-white truncate" title={job.sourceName}>{job.sourceName}</span>
                  <span
                    class="text-[11px] uppercase tracking-wide text-bambu-gray"
                    data-testid={'dispatch-toast-status-' + job.jobId}
                  >
                    {$t('dispatchToast.status.' + job.status)}
                  </span>
                </div>
                {#if job.printerName}<div class="text-[11px] text-bambu-gray truncate">
                    {job.printerName}
                  </div>{/if}
                <div class="text-[11px] text-bambu-gray truncate">
                  {#if waiting}{$t('dispatchToast.awaitingPrinter')}
                  {:else if job.status === 'processing' && job.stage === 'preparing'}{$t(
                      'dispatchToast.preparingFile',
                    )}
                  {:else if job.status === 'processing' && job.uploadBytes != null && job.uploadTotalBytes}
                    {$t(
                      job.uploadProgressPct != null
                        ? 'dispatchToast.uploadingBytesWithProgress'
                        : 'dispatchToast.uploadingBytes',
                      {
                        transferred: formatFileSize(job.uploadBytes),
                        total: formatFileSize(job.uploadTotalBytes),
                        percent: job.uploadProgressPct?.toFixed(1),
                      },
                    )}
                  {:else if job.status === 'failed' && job.failReason}
                    <span class="text-red-400">
                      {$t('dispatchToast.failed.' + job.failReason, { defaultValue: job.failReason })}
                    </span>
                  {/if}
                </div>
                <div class="mt-1 h-1.5 w-full rounded bg-white/10 overflow-hidden">
                  <div
                    class={[
                      'h-full transition-all duration-300',
                      bars[job.status],
                      waiting && 'animate-pulse',
                    ]}
                    style:width={progress + '%'}
                  ></div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        <Icon class={['w-5 h-5 shrink-0', color]} />
        <span class="text-white text-sm break-words min-w-0">{toast.message}</span>
        {#if toast.action}
          <a
            href={toast.action.href}
            target="_blank"
            rel="noopener noreferrer"
            onclick={() => {
              toast.action?.onClick?.();
              dismissToast(toast.id);
            }}
            class="ml-2 px-2 py-1 rounded text-xs font-medium bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30 whitespace-nowrap"
          >
            {toast.action.label}
          </a>
        {/if}
        <button
          onclick={() => dismissToast(toast.id)}
          aria-label={$t('common.dismiss')}
          class="ml-2 text-bambu-gray hover:text-white transition-colors"
        >
          <X class="w-4 h-4" />
        </button>
      {/if}
    </div>
  {/each}
</div>
