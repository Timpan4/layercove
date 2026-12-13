<script lang="ts">
  import { ChevronDown, ChevronRight, FileText, Printer as PrinterIcon, RotateCcw, X } from '@lucide/svelte';
  import { type Printer, type SlicerPipeline, type PipelineRun } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import RunStatusChip from './RunStatusChip.svelte';
  import JobStatusChip from './JobStatusChip.svelte';
  const t = $derived($translate);

  let {
    run,
    pipeline,
    printersById,
    expanded,
    onToggle,
    onCancel,
    onRetry,
    cancelling,
    retrying,
  }: {
    run: PipelineRun;
    pipeline: SlicerPipeline | undefined;
    printersById: Record<number, Printer>;
    expanded: boolean;
    onToggle: () => void;
    onCancel: () => void;
    onRetry: () => void;
    cancelling: boolean;
    retrying: boolean;
  } = $props();
  const inFlight = $derived(['queued', 'slicing', 'dispatching', 'in_progress'].includes(run.status));
  const partial = $derived(run.status === 'partial_failure' || run.status === 'failed');
  const userCancelled = $derived(run.status === 'cancelled' && run.error_message === 'Cancelled by user');
  const targetLabel = $derived(
    run.target_kind === 'printer_class' && run.target_model_class
      ? t('library.runWithPipeline.classTarget', 'Any {{model}}', { model: run.target_model_class })
      : run.target_printer_id && printersById[run.target_printer_id]
        ? printersById[run.target_printer_id].name
        : null,
  );
</script>

<div class="rounded-md border border-bambu-dark-tertiary bg-bambu-dark/40 overflow-hidden">
  <div class="flex items-center gap-2 px-3 py-2">
    <button
      type="button"
      onclick={onToggle}
      aria-label={expanded ? t('common.collapse', 'Collapse') : t('common.expand', 'Expand')}
      aria-expanded={expanded}
      class="text-bambu-gray hover:text-white flex-shrink-0"
    >
      {#if expanded}
        <ChevronDown class="w-4 h-4" />
      {:else}
        <ChevronRight class="w-4 h-4" />
      {/if}
    </button>
    <div class="flex-1 min-w-0">
      <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-sm">
        <span class="font-medium text-white">
          #{run.id}
        </span>
        <span class="text-white truncate">{pipeline?.name ?? run.pipeline_name ?? '—'}</span>
        <RunStatusChip status={run.status} />
        {#if targetLabel}
          <span
            class="text-xs px-1.5 py-0.5 rounded bg-bambu-dark-tertiary text-bambu-gray flex items-center gap-1"
          >
            <PrinterIcon class="w-3 h-3" />
            {targetLabel}
          </span>
        {/if}
        {#if run.parent_run_id}
          <span class="text-xs text-bambu-gray/70 italic">
            {t('pipelineRuns.retryOf', 'retry of #{{n}}', { n: run.parent_run_id })}
          </span>
        {/if}
      </div>
      {#if run.source_filename}
        <div class="mt-0.5 flex items-center gap-1.5 text-xs text-bambu-gray min-w-0">
          <FileText class="w-3 h-3 flex-shrink-0" />
          <span class="truncate" title={run.source_filename}>{run.source_filename}</span>
        </div>
      {/if}
      <div class="mt-0.5 text-xs text-bambu-gray/70 flex flex-wrap items-center gap-x-2">
        <span>{new Date(run.created_at).toLocaleString()}</span>
        {#if run.copies > 1}
          <span class="text-bambu-gray/40">·</span>
          <span>{t('pipelineRuns.copies', '{{n}} copies', { n: run.copies })}</span>
        {/if}
        {#if run.copies_completed > 0 || run.copies_failed > 0 || run.copies_cancelled > 0}
          <span class="text-bambu-gray/40">·</span>
          <span>
            <span class="text-bambu-green">{run.copies_completed}</span>
            /
            {run.copies}
          </span>
          {#if run.copies_failed > 0}
            <span class="text-bambu-gray/40">·</span>
            <span class="text-red-700 dark:text-red-400">
              {t('pipelineRuns.failedCount', '{{n}} failed', { n: run.copies_failed })}
            </span>
          {/if}
        {/if}
      </div>
    </div>
    <div class="flex items-center gap-1 flex-shrink-0">
      {#if inFlight}
        <button
          type="button"
          onclick={onCancel}
          disabled={cancelling}
          aria-label={t('common.cancel', 'Cancel')}
          class="text-xs px-2 py-1 text-red-700 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 rounded disabled:opacity-50 flex items-center gap-1"
        >
          <X class="w-3 h-3" />
          {t('common.cancel', 'Cancel')}
        </button>
      {/if}
      {#if partial}
        <button
          type="button"
          onclick={onRetry}
          disabled={retrying}
          aria-label={t('pipelineRuns.retryFailed', 'Retry failed')}
          class="text-xs px-2 py-1 text-bambu-green hover:bg-bambu-green/10 rounded disabled:opacity-50 flex items-center gap-1"
        >
          <RotateCcw class="w-3 h-3" />
          {t('pipelineRuns.retryFailed', 'Retry failed')}
        </button>
      {/if}
    </div>
  </div>
  {#if expanded}
    <div class="border-t border-bambu-dark-tertiary px-3 py-2 bg-bambu-dark/30">
      <div class="space-y-1.5">
        {#each run.jobs as job (job.id)}
          <div class="flex items-center gap-2 text-xs">
            <span class="text-bambu-gray/60 w-14 flex-shrink-0">
              {t('pipelineRuns.copyN', 'Copy {{n}}', { n: job.copy_index + 1 })}
            </span>
            <JobStatusChip status={job.status} />
            {#if job.assigned_printer_name}
              <span class="text-bambu-gray flex items-center gap-1 truncate">
                <PrinterIcon class="w-3 h-3 text-bambu-gray/60" />
                <span class="text-white truncate">{job.assigned_printer_name}</span>
              </span>
            {/if}
            {#if job.error_message}
              <span class="text-red-700 dark:text-red-400 truncate" title={job.error_message}>
                {job.error_message}
              </span>
            {/if}
          </div>
        {/each}
      </div>
      {#if run.error_message && !userCancelled}
        <div class="text-xs text-red-700 dark:text-red-400 mt-2 pt-2 border-t border-bambu-dark-tertiary">
          {run.error_message}
        </div>
      {/if}
      {#if userCancelled}
        <div class="text-xs text-bambu-gray/70 mt-2 pt-2 border-t border-bambu-dark-tertiary italic">
          {t('pipelineRuns.cancelledByUser', 'Cancelled by user')}
        </div>
      {/if}
    </div>
  {/if}
</div>
