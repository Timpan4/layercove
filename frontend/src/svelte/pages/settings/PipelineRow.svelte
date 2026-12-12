<script lang="ts">
  import { untrack } from 'svelte';
  import { AlertTriangle, Check, Edit2, Printer as PrinterIcon, Trash2, X } from '@lucide/svelte';
  import {
    api,
    type PipelineRun,
    type PresetRef,
    type Printer as PrinterType,
    type SlicerPipeline,
    type UnifiedPresetsResponse,
  } from '../../../api/client';
  import RunStatusBadge from './RunStatusBadge.svelte';
  import PresetLine from './PresetLine.svelte';
  import { t } from '../../i18n';
  import { createQuery } from '../inventory/query.svelte';

  function resolveName(
    presets: UnifiedPresetsResponse | undefined,
    slot: 'printer' | 'process' | 'filament',
    ref: PresetRef,
  ): string | null {
    if (!presets) return null;
    const list = presets[ref.source]?.[slot] ?? [];
    const hit = list.find((p) => p.id === ref.id);
    return hit ? hit.name : null;
  }

  let {
    pipeline,
    presets,
    printers,
    onSave,
    onDelete,
    saving,
    deleting,
  }: {
    pipeline: SlicerPipeline;
    presets: UnifiedPresetsResponse | undefined;
    printers: PrinterType[];
    onSave: (payload: {
      name?: string;
      description?: string | null;
      target_printer_id?: number | null;
      target_kind?: 'specific_printer' | 'printer_class';
      target_model_class?: string | null;
      fanout_strategy?: 'max_parallel' | 'fill_one_first' | 'round_robin';
    }) => void;
    onDelete: () => void;
    saving: boolean;
    deleting: boolean;
  } = $props();

  let editing = $state(false);

  let draftName = $state(untrack(() => pipeline.name));

  let draftDescription = $state(untrack(() => pipeline.description ?? ''));

  let draftTargetPrinterId = $state.raw<number | null>(untrack(() => pipeline.target_printer_id));

  // PR C: target kind, model class, and fanout strategy.
  let draftTargetKind = $state.raw<'specific_printer' | 'printer_class'>(
    untrack(() => (pipeline.target_kind === 'printer_class' ? 'printer_class' : 'specific_printer')),
  );

  let draftTargetModelClass = $state<string>(untrack(() => pipeline.target_model_class ?? ''));

  let draftFanout = $state.raw<'max_parallel' | 'fill_one_first' | 'round_robin'>(
    untrack(() => pipeline.fanout_strategy ?? 'max_parallel'),
  );

  // Installed model classes — derived from the loaded printers list so the
  // dropdown only offers models the user actually has. Same data the row
  // header uses, no second fetch.
  const installedModels = $derived(
    Array.from(new Set(printers.map((p) => p.model).filter((m): m is string => !!m))).sort(),
  );

  // Recent runs for the inline last-run summary. ``enabled: editing === false``
  // avoids re-querying every keystroke while the editor is open.
  const runsListRequest = createQuery(() => ({
    queryKey: ['pipeline-runs', pipeline.id],
    queryFn: () => api.listPipelineRuns(pipeline.id, 1),
    enabled: !editing,
    refetchInterval: 15_000,
  }));
  const { data: runsList } = $derived(runsListRequest.current);

  const lastRun: PipelineRun | undefined = $derived(runsList?.runs?.[0]);

  const printerName = $derived(resolveName(presets, 'printer', pipeline.printer_preset));

  const processName = $derived(resolveName(presets, 'process', pipeline.process_preset));

  const filamentResolutions = $derived(
    pipeline.filament_presets.map((f) => resolveName(presets, 'filament', f)),
  );

  // Collapse identical filaments into a single "All N slots" line — most
  // production pipelines load the same filament into every AMS slot, and
  // listing the same line three times is just noise. Compares raw preset
  // refs (source + id) rather than resolved names so the dedup is correct
  // even when ``presets`` hasn't loaded yet.
  const filamentsAllIdentical = $derived(
    pipeline.filament_presets.length > 1 &&
      pipeline.filament_presets.every(
        (f) => f.source === pipeline.filament_presets[0].source && f.id === pipeline.filament_presets[0].id,
      ),
  );

  const hasStaleRef = $derived(
    presets !== undefined &&
      (printerName === null || processName === null || filamentResolutions.some((n) => n === null)),
  );

  const targetPrinter = $derived(
    pipeline.target_printer_id ? printers.find((p) => p.id === pipeline.target_printer_id) : undefined,
  );

  const isClassTargeting = $derived(pipeline.target_kind === 'printer_class');

  const needsTarget = $derived(
    isClassTargeting ? !pipeline.target_model_class : pipeline.target_printer_id === null,
  );

  const handleSave = () => {
    const trimmedName = draftName.trim();
    if (!trimmedName) return;
    onSave({
      name: trimmedName,
      description: draftDescription.trim() || null,
      target_kind: draftTargetKind,
      // Backend treats 0 as "clear"; null in TS maps to that intent.
      target_printer_id: draftTargetKind === 'specific_printer' ? (draftTargetPrinterId ?? 0) : 0,
      target_model_class: draftTargetKind === 'printer_class' ? draftTargetModelClass || null : null,
      fanout_strategy: draftFanout,
    });
    editing = false;
  };

  const handleCancel = () => {
    draftName = pipeline.name;
    draftDescription = pipeline.description ?? '';
    draftTargetPrinterId = pipeline.target_printer_id;
    draftTargetKind = pipeline.target_kind === 'printer_class' ? 'printer_class' : 'specific_printer';
    draftTargetModelClass = pipeline.target_model_class ?? '';
    draftFanout = pipeline.fanout_strategy ?? 'max_parallel';
    editing = false;
  };
</script>

<div class="rounded-md border border-bambu-dark-tertiary bg-bambu-dark/40 px-3 py-2">
  <div class="flex items-start justify-between gap-3">
    <div class="min-w-0 flex-1">
      {#if editing}<div class="space-y-2">
          <input
            value={draftName}
            oninput={(e) => (draftName = e.currentTarget.value)}
            aria-label={$t('settings.pipelines.field.name', 'Pipeline name')}
            placeholder={$t('settings.pipelines.field.name', 'Pipeline name')}
            class="w-full px-2 py-1 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
          />
          <textarea
            value={draftDescription}
            oninput={(e) => (draftDescription = e.currentTarget.value)}
            aria-label={$t('settings.pipelines.field.description', 'Description')}
            placeholder={$t('settings.pipelines.field.description', 'Description')}
            rows={2}
            class="w-full px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
          ></textarea>
          <!-- PR C — target-kind radio (Specific printer / Printer class)
                  drives whether the printer dropdown or the class picker is
                  active. Both fields are kept on state so toggling back and
                  forth doesn't lose the user's previous pick. -->
          <div>
            <span class="text-xs text-bambu-gray block mb-1">
              {$t('settings.pipelines.field.targetKind', 'Target type')}
            </span>
            <div class="flex gap-3 text-xs">
              <label class="flex items-center gap-1 text-white">
                <input
                  type="radio"
                  name={`target-kind-${pipeline.id}`}
                  value="specific_printer"
                  checked={draftTargetKind === 'specific_printer'}
                  onchange={() => (draftTargetKind = 'specific_printer')}
                  aria-label={$t('settings.pipelines.field.targetKindSpecific', 'Specific printer')}
                />
                {$t('settings.pipelines.field.targetKindSpecific', 'Specific printer')}
              </label>
              <label class="flex items-center gap-1 text-white">
                <input
                  type="radio"
                  name={`target-kind-${pipeline.id}`}
                  value="printer_class"
                  checked={draftTargetKind === 'printer_class'}
                  onchange={() => (draftTargetKind = 'printer_class')}
                  aria-label={$t('settings.pipelines.field.targetKindClass', 'Printer class')}
                />
                {$t('settings.pipelines.field.targetKindClass', 'Printer class')}
              </label>
            </div>
          </div>

          {#if draftTargetKind === 'specific_printer'}<div>
              <label
                for={`settings-target-printer-${pipeline.id}`}
                class="text-xs text-bambu-gray block mb-1"
              >
                {$t('settings.pipelines.field.targetPrinter', 'Target printer')}
              </label>
              <select
                id={`settings-target-printer-${pipeline.id}`}
                value={draftTargetPrinterId ?? ''}
                onchange={(e) =>
                  (draftTargetPrinterId = e.currentTarget.value ? parseInt(e.currentTarget.value, 10) : null)}
                aria-label={$t('settings.pipelines.field.targetPrinter', 'Target printer')}
                class="w-full px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
              >
                <option value="">
                  {$t('settings.pipelines.field.noTarget', '— No target —')}
                </option>
                {#each printers as p (p.id)}
                  <option value={p.id}>
                    {p.name}
                  </option>
                {/each}
              </select>
            </div>{:else}<div class="space-y-2">
              <div>
                <label
                  for={`settings-target-model-class-${pipeline.id}`}
                  class="text-xs text-bambu-gray block mb-1"
                >
                  {$t('settings.pipelines.field.targetModelClass', 'Printer model')}
                </label>
                <select
                  id={`settings-target-model-class-${pipeline.id}`}
                  value={draftTargetModelClass}
                  onchange={(e) => (draftTargetModelClass = e.currentTarget.value)}
                  aria-label={$t('settings.pipelines.field.targetModelClass', 'Printer model')}
                  class="w-full px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
                >
                  <option value="">
                    {$t('settings.pipelines.field.noTarget', '— No target —')}
                  </option>
                  {#each installedModels as m (m)}
                    <option value={m}>
                      {m}
                    </option>
                  {/each}
                </select>
              </div>
              <div>
                <label
                  for={`settings-fanout-strategy-${pipeline.id}`}
                  class="text-xs text-bambu-gray block mb-1"
                >
                  {$t('settings.pipelines.field.fanoutStrategy', 'Fanout strategy')}
                </label>
                <select
                  id={`settings-fanout-strategy-${pipeline.id}`}
                  value={draftFanout}
                  onchange={(e) =>
                    (draftFanout = e.currentTarget.value as
                      'max_parallel' | 'fill_one_first' | 'round_robin')}
                  aria-label={$t('settings.pipelines.field.fanoutStrategy', 'Fanout strategy')}
                  class="w-full px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded text-white"
                >
                  <option value="max_parallel">
                    {$t(
                      'settings.pipelines.field.fanout.max_parallel',
                      'Max parallel — distribute across any idle matching printer',
                    )}
                  </option>
                  <option value="round_robin">
                    {$t(
                      'settings.pipelines.field.fanout.round_robin',
                      'Round robin — cycle through eligible printers',
                    )}
                  </option>
                  <option value="fill_one_first">
                    {$t(
                      'settings.pipelines.field.fanout.fill_one_first',
                      'Fill one first — pin all copies to one printer',
                    )}
                  </option>
                </select>
              </div>
            </div>{/if}
        </div>{:else}
        <!-- Header: name + inline target chip (PR C polish). The target
                  context — specific printer name OR class+strategy — is the
                  thing the operator most needs to read at a glance, so it
                  rides up here next to the title instead of buried below. -->
        <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <h4 class="text-sm font-medium text-white truncate">{pipeline.name}</h4>
          <span
            class={`text-xs px-1.5 py-0.5 rounded inline-flex items-center gap-1 ${
              needsTarget
                ? 'bg-amber-100 dark:bg-amber-500/15 text-amber-700 dark:text-amber-400'
                : 'bg-bambu-dark-tertiary text-bambu-gray'
            }`}
          >
            <PrinterIcon class="w-3 h-3" />
            {#if needsTarget}{$t(
                'settings.pipelines.noTargetHint',
                'Set a target printer to run this',
              )}{:else}{#if isClassTargeting}
                {$t('library.runWithPipeline.classTarget', 'Any {{model}}', {
                  model: pipeline.target_model_class,
                })}
                {#if pipeline.fanout_strategy}<span class="text-bambu-gray/60">
                    {' · '}
                    {$t(
                      `settings.pipelines.field.fanoutShort.${pipeline.fanout_strategy}`,
                      pipeline.fanout_strategy,
                    )}
                  </span>{/if}
              {:else}{targetPrinter?.name ?? ''}{/if}{/if}
          </span>
        </div>
        {#if pipeline.description}<p class="text-xs text-bambu-gray mt-0.5">{pipeline.description}</p>{/if}
      {/if}
    </div>
    <div class="flex items-center gap-1 flex-shrink-0">
      {#if editing}
        <button
          onclick={handleSave}
          disabled={saving || !draftName.trim()}
          aria-label={$t('settings.pipelines.action.save', 'Save')}
          class="p-1.5 text-bambu-green hover:bg-bambu-dark-tertiary rounded disabled:opacity-50"
        >
          <Check class="w-4 h-4" />
        </button>
        <button
          onclick={handleCancel}
          aria-label={$t('settings.pipelines.action.cancel', 'Cancel')}
          class="p-1.5 text-bambu-gray hover:bg-bambu-dark-tertiary rounded"
        >
          <X class="w-4 h-4" />
        </button>
      {:else}
        <button
          onclick={() => (editing = true)}
          aria-label={$t('settings.pipelines.action.rename', 'Rename')}
          class="p-1.5 text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary rounded"
        >
          <Edit2 class="w-4 h-4" />
        </button>
        <button
          onclick={onDelete}
          disabled={deleting}
          aria-label={$t('settings.pipelines.action.delete', 'Delete')}
          class="p-1.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 hover:bg-bambu-dark-tertiary rounded disabled:opacity-50"
        >
          <Trash2 class="w-4 h-4" />
        </button>
      {/if}
    </div>
  </div>

  {#if !editing}<div class="mt-2 grid grid-cols-1 md:grid-cols-2 gap-x-4 gap-y-2 text-xs">
      <!-- Profiles group — printer / process / bed. These travel together
              because they describe the slicer profile bundle that produces a
              single gcode. The full preset name (including the BambuStudio
              ``@BBL <model>`` suffix) is shown verbatim so the user can match
              it 1:1 against what they see in the slicer. -->
      <div class="space-y-0.5">
        <div class="text-[10px] uppercase tracking-wide text-bambu-gray/60">
          {$t('settings.pipelines.group.profiles', 'Profiles')}
        </div>
        <PresetLine
          label={$t('settings.pipelines.slot.printer', 'Printer')}
          ref={pipeline.printer_preset}
          name={printerName}
        />
        <PresetLine
          label={$t('settings.pipelines.slot.process', 'Process')}
          ref={pipeline.process_preset}
          name={processName}
        />
        {#if pipeline.bed_type}<div class="text-bambu-gray">
            <span class="font-medium text-bambu-gray/80">
              {$t('settings.pipelines.slot.bed', 'Bed')}:
            </span>{' '}
            <span class="text-white">{pipeline.bed_type}</span>
          </div>{/if}
      </div>
      <!-- Filaments group — one per AMS slot. When every slot is the same
              filament (the common single-color production-batch case) we
              collapse them into a single ``All 4 slots: PLA Basic`` line. -->
      <div class="space-y-0.5">
        <div class="text-[10px] uppercase tracking-wide text-bambu-gray/60">
          {$t('settings.pipelines.group.filaments', 'Filaments')}
          {#if pipeline.filament_presets.length > 1}<span class="text-bambu-gray/60 normal-case ml-1">
              ({pipeline.filament_presets.length})
            </span>{/if}
        </div>
        {#if filamentsAllIdentical}<PresetLine
            label={$t('settings.pipelines.slot.filamentAll', 'All {{n}} slots', {
              n: pipeline.filament_presets.length,
            })}
            ref={pipeline.filament_presets[0]}
            name={filamentResolutions[0]}
          />{:else}{#each pipeline.filament_presets as f, i (i)}
            <PresetLine
              label={pipeline.filament_presets.length > 1
                ? $t('settings.pipelines.slot.filamentN', 'Filament {{n}}', { n: i + 1 })
                : $t('settings.pipelines.slot.filament', 'Filament')}
              ref={f}
              name={filamentResolutions[i]}
            />
          {/each}{/if}
      </div>
    </div>{/if}

  {#if !editing && lastRun}<div class="mt-1.5 text-xs text-bambu-gray flex items-center gap-1">
      <span class="font-medium text-bambu-gray/80">
        {$t('settings.pipelines.runs.lastRun', 'Last run')}:
      </span>{' '}
      <RunStatusBadge status={lastRun.status} />
      {#if lastRun.created_at}<span class="text-bambu-gray/60">
          · {new Date(lastRun.created_at).toLocaleString()}
        </span>{/if}
    </div>{/if}

  {#if needsTarget && !editing}<div
      class="mt-2 flex items-center gap-1.5 text-xs text-amber-700 dark:text-amber-400"
    >
      <AlertTriangle class="w-3.5 h-3.5" />
      {$t('settings.pipelines.noTargetWarning', 'Set a target printer before running this pipeline.')}
    </div>{/if}

  {#if hasStaleRef && !editing}<div
      class="mt-2 flex items-center gap-1.5 text-xs text-amber-700 dark:text-amber-400"
    >
      <AlertTriangle class="w-3.5 h-3.5" />
      {$t(
        'settings.pipelines.staleWarning',
        'One or more referenced presets no longer exist. Re-save this pipeline from the Slice dialog to fix.',
      )}
    </div>{/if}
</div>
