<script lang="ts">
  import { Filter, Loader2, Printer as PrinterIcon, RefreshCw, Trash2, Workflow } from '@lucide/svelte';
  import { api, type Printer, type SlicerPipeline } from '../../api/client';
  import { t as translate } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { resource, action } from './operations/requests.svelte';
  import RunRow from './operations/RunRow.svelte';
  import FilterDropdown from './operations/FilterDropdown.svelte';
  import ConfirmModal from './operations/ConfirmModal.svelte';
  const t = $derived($translate);

  const STATUSES = [
    '',
    'queued',
    'slicing',
    'dispatching',
    'in_progress',
    'completed',
    'partial_failure',
    'failed',
    'cancelled',
  ] as const;

  const PAGE_LIMIT = 25;
  let statusFilter = $state<string>('');
  let pipelineFilter = $state<number | null>(null);
  let targetFilter = $state<string>('');
  let offset = $state(0);
  let expanded = $state<Set<number>>(new Set());
  let showClearConfirm = $state(false);
  const pipelinesRequest = resource(() => api.listSlicerPipelines());
  const pipelines = $derived(pipelinesRequest.data);
  const printersRequest = resource(() => api.getPrinters());
  const printers = $derived(printersRequest.data);
  const printersById: Record<number, Printer> = $derived(
    Object.fromEntries((printers ?? []).map((printer) => [printer.id, printer])),
  );
  const targetPrinterId = $derived(
    targetFilter.startsWith('p:') ? parseInt(targetFilter.slice(2), 10) : undefined,
  );
  const targetModelClass = $derived(targetFilter.startsWith('c:') ? targetFilter.slice(2) : undefined);
  const runsListRequest = resource(
    () =>
      api.listAllPipelineRuns({
        limit: PAGE_LIMIT,
        offset,
        pipelineId: pipelineFilter ?? undefined,
        status: statusFilter || undefined,
        targetPrinterId,
        targetModelClass,
      }),
    undefined,
    15_000,
  );
  const runsList = $derived(runsListRequest.data);
  const isLoading = $derived(runsListRequest.isLoading);
  const cancelMutation = action({
    mutationFn: (runId: number) => api.cancelPipelineRun(runId),
    onSuccess: () => {
      void runsListRequest.refresh();
      showToast(t('pipelineRuns.toast.cancelled', 'Run cancelled'), 'success');
    },
    onError: (err: Error) =>
      showToast(err.message || t('pipelineRuns.toast.cancelFailed', 'Cancel failed'), 'error'),
  });
  const retryMutation = action({
    mutationFn: (runId: number) => api.retryFailedPipelineRun(runId),
    onSuccess: () => {
      void runsListRequest.refresh();
      showToast(t('pipelineRuns.toast.retryStarted', 'Retry started'), 'success');
    },
    onError: (err: Error) =>
      showToast(err.message || t('pipelineRuns.toast.retryFailed', 'Retry failed'), 'error'),
  });
  const clearMutation = action({
    mutationFn: () => api.clearTerminalPipelineRuns(),
    onSuccess: (result) => {
      void runsListRequest.refresh();
      showClearConfirm = false;
      offset = 0;
      showToast(t('pipelineRuns.toast.cleared', '{{n}} runs cleared', { n: result.deleted }), 'success');
    },
    onError: (err: Error) =>
      showToast(err.message || t('pipelineRuns.toast.clearFailed', 'Clear failed'), 'error'),
  });
  const runs = $derived(runsList?.runs ?? []);
  const total = $derived(runsList?.total ?? 0);
  $effect(() => {
    if (runsList && !isLoading && !runsListRequest.error && offset > 0 && offset >= total) {
      offset = Math.max(0, Math.ceil(total / PAGE_LIMIT) - 1) * PAGE_LIMIT;
    }
  });
  const pipelinesById: Record<number, SlicerPipeline> = $derived(
    Object.fromEntries((pipelines?.pipelines ?? []).map((pipeline) => [pipeline.id, pipeline])),
  );
  const toggle = (runId: number) => {
    const next = new Set(expanded);
    if (next.has(runId)) next.delete(runId);
    else next.add(runId);
    expanded = next;
  };
  const hasFilter = $derived(!!(statusFilter || pipelineFilter !== null || targetFilter));
  const targetOptions = $derived.by(() => {
    const printerIds = new Set<number>();
    const classes = new Set<string>();
    for (const p of pipelines?.pipelines ?? []) {
      if (p.target_kind === 'printer_class' && p.target_model_class) {
        classes.add(p.target_model_class);
      } else if (p.target_printer_id) {
        printerIds.add(p.target_printer_id);
      }
    }
    return {
      printers: (printers ?? []).filter((pr) => printerIds.has(pr.id)),
      classes: Array.from(classes).sort(),
    };
  });
</script>

<div>
  <div class="flex flex-wrap items-center gap-2 mb-4 text-sm">
    <button
      type="button"
      onclick={() => runsListRequest.refresh()}
      aria-label={t('common.refresh', 'Refresh')}
      title={t('common.refresh', 'Refresh')}
      class="p-1.5 text-bambu-gray hover:text-white border border-bambu-dark-tertiary rounded"
    >
      <RefreshCw class="w-3.5 h-3.5" />
    </button>
    <FilterDropdown
      icon={Workflow}
      ariaLabel={t('pipelineRuns.filter.pipeline', 'Pipeline')}
      value={pipelineFilter === null ? '' : String(pipelineFilter)}
      onChange={(v) => {
        offset = 0;
        pipelineFilter = v ? parseInt(v, 10) : null;
      }}
      options={[
        { value: '', label: t('pipelineRuns.filter.allPipelines', 'All pipelines') },
        ...(pipelines?.pipelines ?? []).map((p) => ({
          value: String(p.id),
          label: p.name,
        })),
      ]}
    />
    <FilterDropdown
      icon={Filter}
      ariaLabel={t('pipelineRuns.filter.status', 'Status')}
      value={statusFilter}
      onChange={(v) => {
        offset = 0;
        statusFilter = v;
      }}
      options={STATUSES.map((s) => ({
        value: s,
        label:
          s === ''
            ? t('pipelineRuns.filter.allStatus', 'All statuses')
            : t(`settings.pipelines.runs.status.${s}`, s),
      }))}
    />
    {#if targetOptions.printers.length > 0 || targetOptions.classes.length > 0}
      <FilterDropdown
        icon={PrinterIcon}
        ariaLabel={t('pipelineRuns.filter.target', 'Target')}
        value={targetFilter}
        onChange={(v) => {
          offset = 0;
          targetFilter = v;
        }}
        options={[
          { value: '', label: t('pipelineRuns.filter.allTargets', 'All targets') },
          ...targetOptions.printers.map((p) => ({
            value: `p:${p.id}`,
            label: p.name,
            group: t('settings.pipelines.field.targetKindSpecific', 'Specific printer'),
          })),
          ...targetOptions.classes.map((c) => ({
            value: `c:${c}`,
            label: t('library.runWithPipeline.classTarget', 'Any {{model}}', { model: c }),
            group: t('settings.pipelines.field.targetKindClass', 'Printer class'),
          })),
        ]}
      />
    {/if}
    {#if hasFilter}
      <button
        type="button"
        onclick={() => {
          statusFilter = '';
          pipelineFilter = null;
          targetFilter = '';
          offset = 0;
        }}
        class="text-xs text-bambu-gray hover:text-white"
      >
        {t('pipelineRuns.filter.clear', 'Clear filters')}
      </button>
    {/if}
    <div class="ml-auto flex items-center gap-2 text-xs text-bambu-gray">
      {#if !isLoading && total > 0}
        <span>{t('pipelineRuns.totalCount', '{{n}} run', { n: total, count: total })}</span>
      {/if}
      <button
        type="button"
        onclick={() => (showClearConfirm = true)}
        disabled={total === 0}
        class="flex items-center gap-1 px-2 py-1 text-red-700 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 rounded disabled:opacity-50 disabled:cursor-not-allowed"
      >
        <Trash2 class="w-3 h-3" />
        {t('pipelineRuns.clearLog', 'Clear log')}
      </button>
    </div>
  </div>
  {#if showClearConfirm}
    <ConfirmModal
      title={t('pipelineRuns.clearConfirmTitle', 'Clear log?')}
      message={t(
        'pipelineRuns.clearConfirmBody',
        'Delete every completed, failed, cancelled, and partial-failure pipeline run? In-flight runs are kept. This cannot be undone.',
      )}
      confirmText={t('pipelineRuns.clearConfirmAction', 'Clear')}
      variant="danger"
      isLoading={clearMutation.isPending}
      onCancel={() => (showClearConfirm = false)}
      onConfirm={() => clearMutation.mutate()}
    />
  {/if}
  {#if runsListRequest.error}
    <p role="alert" class="text-red-500">{runsListRequest.error.message}</p>
  {/if}
  {#if isLoading}
    <div class="flex items-center gap-2 text-bambu-gray">
      <Loader2 class="w-4 h-4 animate-spin" />
      {t('pipelineRuns.loading', 'Loading…')}
    </div>
  {/if}
  {#if !isLoading && !runsListRequest.error && runs.length === 0}
    <p class="text-sm text-bambu-gray">
      {hasFilter
        ? t('pipelineRuns.filter.noMatches', 'No runs match the current filters.')
        : t('pipelineRuns.empty', 'No pipeline runs yet.')}
    </p>
  {/if}
  {#if !isLoading && runs.length > 0}
    <div class="space-y-1.5">
      {#each runs as run (run.id)}
        <RunRow
          {run}
          pipeline={run.pipeline_id ? pipelinesById[run.pipeline_id] : undefined}
          {printersById}
          expanded={expanded.has(run.id)}
          onToggle={() => toggle(run.id)}
          onCancel={() => cancelMutation.mutate(run.id)}
          onRetry={() => retryMutation.mutate(run.id)}
          cancelling={cancelMutation.isPending}
          retrying={retryMutation.isPending}
        />
      {/each}
    </div>
  {/if}
  {#if !isLoading && total > PAGE_LIMIT}
    <div class="flex items-center justify-between mt-4 text-sm">
      <button
        type="button"
        onclick={() => (offset = Math.max(0, offset - PAGE_LIMIT))}
        disabled={offset === 0}
        class="px-3 py-1.5 rounded border border-bambu-dark-tertiary disabled:opacity-50 text-bambu-gray hover:text-white"
      >
        {t('common.previous', 'Previous')}
      </button>
      <span class="text-bambu-gray text-xs">
        {t('pipelineRuns.pagination', '{{start}}–{{end}} of {{total}}', {
          start: offset + 1,
          end: Math.min(offset + PAGE_LIMIT, total),
          total,
        })}
      </span>
      <button
        type="button"
        onclick={() => (offset = offset + PAGE_LIMIT)}
        disabled={offset + PAGE_LIMIT >= total}
        class="px-3 py-1.5 rounded border border-bambu-dark-tertiary disabled:opacity-50 text-bambu-gray hover:text-white"
      >
        {t('common.next', 'Next')}
      </button>
    </div>
  {/if}
</div>
