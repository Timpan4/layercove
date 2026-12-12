<script lang="ts">
  import { AlertTriangle, Cog, Loader2, Play, Printer as PrinterIcon, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { dialog } from './dialog';
  import { api, type PipelineEligibilityReport, type SlicerPipeline } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { resource } from './resource.svelte';
  import { useSliceJobTracker } from '../dispatch/sliceJobTracker.svelte';
  const { trackJob, isCurrentSession } = useSliceJobTracker();
  type RunPipelineSource =
    { kind: 'libraryFile'; id: number; filename: string } | { kind: 'archive'; id: number; filename: string };

  interface RunWithPipelineModalProps {
    source: RunPipelineSource;
    onClose: () => void;
    returnFocusTo?: HTMLElement | null;
  }
  let { source, onClose, returnFocusTo }: RunWithPipelineModalProps = $props();
  let picked = $state.raw<SlicerPipeline | null>(null);
  let report = $state.raw<PipelineEligibilityReport | null>(null);
  let copies = $state(1);
  let busy = $state(false);
  const list = resource(() => api.listSlicerPipelines());
  const printers = resource(() => api.getPrinters());
  const settings = resource(api.getSettings);
  const pipelines = $derived(list.data?.pipelines ?? []);
  const printerById = $derived(
    Object.fromEntries((printers.data ?? []).map((printer) => [printer.id, printer])),
  );
  const maxCopies = $derived(settings.data?.pipeline_max_copies ?? 50);
  const sourceRef = $derived({ kind: source.kind, id: source.id });
  const loading = $derived(list.loading || busy);
  async function handlePick(pipeline: SlicerPipeline) {
    if (busy) return;
    if (
      !pipeline.target_printer_id &&
      !(pipeline.target_kind === 'printer_class' && pipeline.target_model_class)
    ) {
      showToast(
        $t(
          'library.runWithPipeline.noTargetMessage',
          'This pipeline has no target printer set. Open it in Settings to pick one.',
        ),
        'error',
      );
      return;
    }
    busy = true;
    try {
      const result = await api.checkPipelineEligibility(pipeline.id, sourceRef);
      if (!isCurrentSession()) return;
      if (result.ok) await run(pipeline, false);
      else {
        picked = pipeline;
        report = result;
      }
    } catch (err) {
      if (isCurrentSession()) showToast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      busy = false;
    }
  }
  async function run(pipeline: SlicerPipeline, force: boolean) {
    busy = true;
    try {
      const result = await api.runPipeline(
        pipeline.id,
        sourceRef,
        force,
        Math.max(1, Math.min(maxCopies, copies)),
      );
      if (!isCurrentSession()) return;
      if (result.slice_job_id) trackJob(result.slice_job_id, source.kind, source.filename);
      showToast($t('library.runWithPipeline.toast.started', 'Pipeline run started'), 'success');
      onClose();
    } catch (err) {
      if (!isCurrentSession()) return;
      showToast(
        err instanceof Error
          ? err.message
          : $t('library.runWithPipeline.toast.failed', 'Could not start run'),
        'error',
      );
    } finally {
      busy = false;
    }
  }
  function issueText(issue: PipelineEligibilityReport['issues'][number]) {
    switch (issue.kind) {
      case 'printer_not_set':
        return $t('library.runWithPipeline.issue.printerNotSet', 'No target printer set on this pipeline.');
      case 'printer_not_found':
        return $t('library.runWithPipeline.issue.printerNotFound', 'Target printer no longer exists.');
      case 'printer_disabled':
        return $t('library.runWithPipeline.issue.printerDisabled', 'Target printer is disabled.');
      case 'printer_offline':
        return $t('library.runWithPipeline.issue.printerOffline', 'Target printer is offline.');
      case 'filament_type_mismatch':
        return $t(
          'library.runWithPipeline.issue.filamentType',
          'Filament slot {{slot}}: expected {{expected}}, AMS has {{actual}}',
          {
            slot: (issue.slot_index ?? 0) + 1,
            expected: issue.expected ?? '?',
            actual: issue.actual ?? '?',
          },
        );
      case 'filament_color_mismatch':
        return $t(
          'library.runWithPipeline.issue.filamentColor',
          'Filament slot {{slot}}: colour differs (expected {{expected}}, AMS has {{actual}})',
          {
            slot: (issue.slot_index ?? 0) + 1,
            expected: issue.expected ?? '?',
            actual: issue.actual ?? '?',
          },
        );
      case 'ams_slot_missing':
        return $t(
          'library.runWithPipeline.issue.amsSlotMissing',
          'AMS slot {{slot}} not available on this printer',
          {
            slot: (issue.slot_index ?? 0) + 1,
          },
        );
      case 'filament_unverified':
        return $t(
          'library.runWithPipeline.issue.filamentUnverified',
          'Filament slot {{slot}} comes from a cloud / standard preset and could not be statically verified.',
          {
            slot: (issue.slot_index ?? 0) + 1,
          },
        );
      default:
        return issue.kind;
    }
  }
</script>

<div
  class="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
  use:dialog={{ close: onClose, busy, returnFocusTo }}
  tabindex={-1}
  onpointerup={(event) => {
    if (event.target === event.currentTarget && !busy) onClose();
  }}
  role="dialog"
  aria-modal="true"
  aria-label={$t('library.runWithPipeline.modalTitle', 'Run with pipeline')}
>
  <div
    class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-2xl w-full max-w-md max-h-[80vh] flex flex-col overflow-hidden"
  >
    <div class="flex items-center justify-between px-4 py-3 border-b border-bambu-dark-tertiary">
      <h3 class="text-sm font-semibold text-white flex items-center gap-2">
        <Play class="w-4 h-4 text-bambu-green" />
        {picked && report
          ? $t('library.runWithPipeline.confirmTitle', 'Confirm run')
          : $t('library.runWithPipeline.modalTitle', 'Run with pipeline')}
      </h3>
      <button
        type="button"
        onclick={() => {
          if (!busy) onClose();
        }}
        disabled={busy}
        aria-label={$t('common.close', 'Close')}
        class="text-bambu-gray hover:text-white"
      >
        <X class="w-4 h-4" />
      </button>
    </div>

    <div class="flex-1 overflow-y-auto p-4 space-y-3">
      {#if picked && report}
        <div class="text-xs text-bambu-gray">
          <p>
            {$t('library.runWithPipeline.confirmIntro', 'Pre-flight found issues with this run')}:
          </p>
          <p class="mt-1">
            <span class="text-bambu-gray/70">{$t('library.runWithPipeline.sourceHint', 'Source')}: </span>
            <span class="text-white">{source.filename}</span>
          </p>
          <p>
            <span class="text-bambu-gray/70">{$t('library.runWithPipeline.pipelineHint', 'Pipeline')}: </span>
            <span class="text-white">{picked.name}</span>
          </p>
          {#if report.target_printer_name}<p>
              <span class="text-bambu-gray/70">{$t('library.runWithPipeline.targetHint', 'Target')}: </span>
              <span class="text-white">{report.target_printer_name}</span>
            </p>{/if}
        </div>

        <ul class="space-y-1.5">
          {#each report.issues as issue}
            <li class="flex items-start gap-2 text-xs">
              <AlertTriangle class="w-3.5 h-3.5 text-amber-600 dark:text-amber-400 flex-shrink-0 mt-0.5" />
              <span class="text-bambu-gray">
                {issueText(issue)}
              </span>
            </li>
          {/each}
        </ul>

        <div class="flex items-center justify-end gap-2 pt-2 border-t border-bambu-dark-tertiary">
          <button
            type="button"
            onclick={() => {
              picked = null;
              report = null;
            }}
            disabled={busy}
            class="px-3 py-1.5 text-xs text-bambu-gray hover:text-white"
          >
            {$t('common.back', 'Back')}
          </button>
          <button
            type="button"
            onclick={() => picked && run(picked, true)}
            disabled={busy}
            class="px-3 py-1.5 text-xs bg-amber-500 hover:bg-amber-600 text-white rounded disabled:opacity-50 flex items-center gap-1"
          >
            {#if busy}<Loader2 class="w-3 h-3 animate-spin" />{:else}<Play class="w-3 h-3" />{/if}
            {$t('library.runWithPipeline.runAnyway', 'Run anyway')}
          </button>
        </div>
      {:else}
        <p class="text-xs text-bambu-gray">
          {$t('library.runWithPipeline.sourceHint', 'Source')}:{' '}
          <span class="text-white">{source.filename}</span>
        </p>
        <div class="flex items-center gap-2">
          <label class="text-xs text-bambu-gray" for="run-pipeline-copies">
            {$t('library.runWithPipeline.copies', 'Copies')}:
          </label>
          <input
            id="run-pipeline-copies"
            type="number"
            min={1}
            max={maxCopies}
            value={copies}
            disabled={busy}
            oninput={(e) => {
              const n = parseInt(e.currentTarget.value, 10);
              if (Number.isNaN(n)) return;
              copies = Math.max(1, Math.min(maxCopies, n));
              e.currentTarget.value = String(copies);
            }}
            aria-label={$t('library.runWithPipeline.copies', 'Copies')}
            class="w-20 px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
          />
          <span class="text-xs text-bambu-gray/60">
            {$t('library.runWithPipeline.copiesHint', 'max {{n}}', { n: maxCopies })}
          </span>
        </div>
        {#if loading}<div class="flex items-center gap-2 text-sm text-bambu-gray">
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('library.runWithPipeline.loading', 'Loading…')}
          </div>{/if}
        {#if !loading && pipelines.length === 0}<p class="text-sm text-bambu-gray">
            {$t(
              'library.runWithPipeline.empty',
              'No pipelines saved yet. Open the Slice dialog and click "Save as pipeline" to create one.',
            )}
          </p>{/if}
        {#if !loading && pipelines.length > 0}<ul
            class="space-y-1.5"
            aria-label={$t('library.runWithPipeline.pipelineListAria', 'Available pipelines')}
          >
            {#each pipelines as p (p.id)}
              {@const isClass = p.target_kind === 'printer_class'}
              {@const targetName = p.target_printer_id ? printerById[p.target_printer_id]?.name : null}
              {@const classLabel =
                isClass && p.target_model_class
                  ? $t('library.runWithPipeline.classTarget', 'Any {{model}}', {
                      model: p.target_model_class,
                    })
                  : null}
              {@const hasTarget = !!(p.target_printer_id || (isClass && p.target_model_class))}
              <li>
                <button
                  type="button"
                  onclick={() => handlePick(p)}
                  disabled={!hasTarget}
                  class="w-full text-left px-3 py-2 rounded-md border border-bambu-dark-tertiary bg-bambu-dark/40 hover:bg-bambu-dark-tertiary disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
                >
                  <div class="flex items-center gap-2">
                    <Cog class="w-3.5 h-3.5 text-bambu-green flex-shrink-0" />
                    <span class="text-sm font-medium text-white truncate">{p.name}</span>
                  </div>
                  <div class="mt-1 text-xs text-bambu-gray flex items-center gap-1">
                    <PrinterIcon class="w-3 h-3" />
                    {#if classLabel}<span>{classLabel}</span>{:else if targetName}<span>
                        {targetName}
                      </span>{:else}<span class="text-amber-700 dark:text-amber-400">
                        {$t('library.runWithPipeline.noTarget', 'No target printer set')}
                      </span>{/if}
                  </div>
                </button>
              </li>
            {/each}
          </ul>{/if}
      {/if}
    </div>
  </div>
</div>
