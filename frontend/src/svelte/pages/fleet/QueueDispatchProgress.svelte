<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { type QueueDispatchProgress as Progress } from '../../../api/client';
  import { formatFileSize } from '../../../utils/file';
  import { t } from '../../i18n';
  import { untrack, onMount } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    progress,
  }: {
    progress: Progress;
  } = $props();
  let now = $state.raw(untrack(Date.now));
  onMount(() => {
    const timer = window.setInterval(() => (now = Date.now()), 1000);
    return () => window.clearInterval(timer);
  });
  const timestamp = $derived(
    /(?:Z|[+-]\d\d:\d\d)$/.test(progress.stage_started_at)
      ? progress.stage_started_at
      : `${progress.stage_started_at}Z`,
  );
  const elapsed = $derived(Math.max(0, Math.floor((now - Date.parse(timestamp)) / 1000)));
  const percent = $derived(
    progress.total_bytes && progress.bytes_transferred != null
      ? Math.max(0, Math.min(100, (progress.bytes_transferred / progress.total_bytes) * 100))
      : null,
  );
  const label = $derived(
    progress.stage === 'preparing'
      ? $t('queue.dispatch.preparing')
      : progress.stage === 'uploading'
        ? $t('queue.dispatch.uploading')
        : $t('queue.dispatch.awaitingPrinter'),
  );
</script>

<div
  class="mt-2 space-y-1 text-xs text-bambu-gray-light"
  role="status"
  aria-label={$t('queue.dispatch.progressLabel')}
>
  <div class="flex items-center gap-2">
    <Loader2 class="h-3.5 w-3.5 animate-spin" />
    <span>{label}</span>{#if Number.isFinite(elapsed)}<span class="ml-auto">
        {$t('queue.dispatch.elapsed', {
          seconds: elapsed,
        })}
      </span>{/if}
  </div>
  {#if progress.stage === 'uploading' && percent !== null}
    <div
      role="progressbar"
      aria-label={$t('queue.dispatch.uploadProgress')}
      aria-valuenow={Math.round(percent)}
      aria-valuemin={0}
      aria-valuemax={100}
      class="h-1.5 overflow-hidden rounded bg-bambu-dark-tertiary"
    >
      <div
        class="h-full bg-bambu-green transition-all"
        style={inlineStyles({
          width: `${percent}%`,
        })}
      ></div>
    </div>
    <span>
      {$t('queue.dispatch.uploadSummary', {
        transferred: formatFileSize(progress.bytes_transferred ?? 0),
        total: formatFileSize(progress.total_bytes!),
        percent: Math.round(percent),
      })}
    </span>
    {#if percent === 100}<p>{$t('queue.dispatch.waitingForUpload')}</p>{/if}
  {/if}
  {#if progress.stage === 'awaiting_printer'}<p>{$t('queue.dispatch.waitingForStart')}</p>{/if}
</div>
