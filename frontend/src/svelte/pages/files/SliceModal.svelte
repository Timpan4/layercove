<script lang="ts">
  import { Cog, Loader2, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { dialog } from './dialog';
  import { api, type SliceRequest } from '../../../api/client';
  import type { PlateFilament } from '../../../types/plates';
  import { resource } from './resource.svelte';
  import { useSliceJobTracker } from '../dispatch/sliceJobTracker.svelte';
  import { useCatalogSliceSelection } from '../dispatch/catalogSliceSelection.svelte';
  import CatalogSliceSelector from '../dispatch/CatalogSliceSelector.svelte';
  import PlatePickerModal from './PlatePickerModal.svelte';
  import FilamentAnalysisSpinner from './FilamentAnalysisSpinner.svelte';
  type SliceSource =
    { kind: 'libraryFile'; id: number; filename: string } | { kind: 'archive'; id: number; filename: string };

  interface SliceModalProps {
    source: SliceSource;
    onClose: () => void;
  }
  let { source, onClose }: SliceModalProps = $props();
  const { trackJob, isCurrentSession } = useSliceJobTracker();
  let selectedPlate = $state<number | null>(null);
  let sliceAllPlates = $state(false);
  let arrange = $state(true);
  let bedType = $state<string | null>(null);
  let errorMessage = $state<string | null>(null);
  let isEnqueuing = $state(false);
  const platesQuery = resource(async () =>
    source.kind === 'libraryFile' ? api.getLibraryFilePlates(source.id) : api.getArchivePlates(source.id),
  );
  const totalPlateCount = $derived(platesQuery.data?.plates?.length ?? 0);
  const isMultiPlate = $derived(!!platesQuery.data?.is_multi_plate && totalPlateCount > 1);
  const needsPlatePicker = $derived(isMultiPlate && selectedPlate == null && !sliceAllPlates);
  const canSliceAll = $derived(isMultiPlate && !needsPlatePicker);
  const requirementsPlateId = $derived(sliceAllPlates ? undefined : (selectedPlate ?? 1));
  const previewRequestId = $derived.by(() => {
    const random =
      typeof crypto !== 'undefined' && 'randomUUID' in crypto
        ? crypto.randomUUID()
        : `${Date.now()}-${Math.random().toString(36).slice(2)}`;
    // Tag the id with the (source, plate scope) so logs/Network panel show which
    // pair owns the poll.
    return `${source.kind}-${source.id}-p${requirementsPlateId ?? 'all'}-${random}`;
  });
  const filamentReqsQuery = resource<{ filaments: PlateFilament[] }>(() => {
    if (platesQuery.loading || needsPlatePicker) return;
    return source.kind === 'libraryFile'
      ? api.getLibraryFileFilamentRequirements(source.id, requirementsPlateId, previewRequestId)
      : api.getArchiveFilamentRequirements(source.id, requirementsPlateId, previewRequestId);
  });
  const filamentSlots = $derived.by<PlateFilament[]>(() => {
    const reqs = filamentReqsQuery.data?.filaments ?? [];
    const base: PlateFilament[] =
      reqs.length > 0 ? reqs : [{ slot_id: 1, type: '', color: '', used_grams: 0, used_meters: 0 }];
    if (sliceAllPlates) {
      return base.map((slot) => ({ ...slot, used_in_plate: true }));
    }
    return base;
  });
  const catalogSelection = useCatalogSliceSelection({
    get filamentSlots() {
      return filamentSlots;
    },
    get embeddedProcess() {
      return platesQuery.data?.embedded_process ?? null;
    },
  });
  const selectedPrinter = $derived(
    catalogSelection.activePrinters.find((printer) => printer.id === catalogSelection.printerId),
  );
  const showBedType = $derived(selectedPrinter?.provider === 'bambu');
  const isReady = $derived(
    catalogSelection.resolvedSelection !== null &&
      !filamentReqsQuery.loading &&
      !!filamentReqsQuery.data &&
      !platesQuery.loading,
  );
  // Body builder shared by the single-plate and slice-all paths. ``plate``
  // is the 1-indexed plate number to slice, or ``null`` for STL / single-
  // plate 3MF sources where the field is omitted entirely.
  function buildSliceBody(plate: number | null): SliceRequest {
    const catalog = catalogSelection.resolvedSelection;
    if (!catalog) {
      throw new Error($t('slice.allPresetsRequired'));
    }
    return {
      arrange,
      destination_artifact_kind: catalog.destinationArtifactKind,
      printer_preset: catalog.printerPreset,
      process_preset: catalog.processPreset,
      filament_preset: catalog.filamentPresets[0],
      filament_presets: catalog.filamentPresets,
      catalog_printer_id: catalog.printerId,
      catalog_binding_id: catalog.bindingId,
      catalog_process_profile_id: catalog.processProfileId,
      catalog_filament_profile_ids: catalog.filamentProfileIds,
      catalog_acknowledgement: catalog.acknowledgement,
      catalog_selection_evidence: catalog.evidence,
      ...(plate != null ? { plate } : {}),
      ...(showBedType && bedType != null ? { bed_type: bedType } : {}),
    };
  }

  async function enqueue() {
    if (!isReady || isEnqueuing) return;
    isEnqueuing = true;
    errorMessage = null;
    try {
      // The API distinguishes 'all plates' (0) from an omitted single-plate default.
      const body = buildSliceBody(sliceAllPlates ? 0 : selectedPlate);
      const result =
        source.kind === 'libraryFile'
          ? await api.sliceLibraryFile(source.id, body)
          : await api.sliceArchive(source.id, body);
      if (!isCurrentSession()) return;
      trackJob(result.job_id, source.kind, source.filename);
      onClose();
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      isEnqueuing = false;
    }
  }
  const BED_TYPE_OPTIONS: { value: string; labelKey: string; fallback: string }[] = [
    { value: 'Cool Plate', labelKey: 'slice.bedType.coolPlate', fallback: 'Cool Plate' },
    {
      value: 'Cool Plate (SuperTack)',
      labelKey: 'slice.bedType.coolPlateSuperTack',
      fallback: 'Cool Plate SuperTack',
    },
    { value: 'Engineering Plate', labelKey: 'slice.bedType.engineering', fallback: 'Engineering Plate' },
    { value: 'High Temp Plate', labelKey: 'slice.bedType.highTemp', fallback: 'High Temp Plate' },
    { value: 'Textured PEI Plate', labelKey: 'slice.bedType.texturedPEI', fallback: 'Textured PEI Plate' },
    { value: 'Smooth PEI Plate', labelKey: 'slice.bedType.smoothPEI', fallback: 'Smooth PEI Plate' },
  ];
</script>

{#if needsPlatePicker && platesQuery.data}
  <PlatePickerModal
    plates={platesQuery.data.plates}
    intent="slice"
    onSelect={(index) => (selectedPlate = index)}
    onSelectAll={() => (sliceAllPlates = true)}
    {onClose}
  />
{:else}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget && !isEnqueuing) onClose();
    }}
  >
    <div
      class="w-full max-w-xl max-h-[85vh] flex flex-col rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary/60"
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      aria-label={$t('slice.title')}
      use:dialog={{ close: onClose, busy: isEnqueuing }}
    >
      <div
        class="flex-shrink-0 flex items-start justify-between gap-3 px-4 pt-4 pb-3 border-b border-bambu-dark-tertiary/40"
      >
        <div class="min-w-0">
          <h3 class="text-white font-medium flex items-center gap-2">
            <Cog class="w-4 h-4" />
            {$t('slice.title')}
          </h3>
          <p class="text-xs text-bambu-gray mt-1 truncate" title={source.filename}>
            {source.filename}
            {selectedPlate != null
              ? ` • ${$t('archives.platePicker.plateLabel', { index: selectedPlate })}`
              : ''}
          </p>
        </div>
        <button
          onclick={onClose}
          disabled={isEnqueuing}
          class="flex-shrink-0 text-bambu-gray hover:text-white transition-colors disabled:opacity-50"
          aria-label={$t('common.close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      <div class="flex-1 overflow-y-auto p-4 space-y-4">
        {#if platesQuery.loading || catalogSelection.loading}<div
            class="flex items-center gap-2 text-bambu-gray text-sm"
          >
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('slice.loadingPresets')}
          </div>{/if}

        {#if !platesQuery.loading}
          <CatalogSliceSelector selection={catalogSelection} {filamentSlots} disabled={isEnqueuing} />
          <label class="flex items-center gap-2 text-sm text-white">
            <input
              type="checkbox"
              checked={arrange}
              onchange={(event) => (arrange = event.currentTarget.checked)}
              disabled={isEnqueuing}
            />Arrange on selected printer bed
          </label>
          <p class="text-xs text-bambu-gray">
            Uncheck to preserve source placement. Check the sliced preview before printing.
          </p>

          {#if showBedType}<label class="block">
              <span class="block text-xs text-bambu-gray mb-1">
                {$t('slice.bedType.label')}
              </span>
              <select
                value={bedType ?? ''}
                onchange={(e) => (bedType = e.currentTarget.value || null)}
                disabled={isEnqueuing}
                class="w-full px-3 py-2 rounded-md bg-bambu-dark border border-bambu-dark-tertiary text-white text-sm focus:outline-none focus:border-bambu-gray disabled:opacity-50"
              >
                <option value="">{$t('slice.bedType.auto')}</option>
                {#each BED_TYPE_OPTIONS as opt (opt.value)}
                  <option value={opt.value}>
                    {$t(opt.labelKey, opt.fallback)}
                  </option>
                {/each}
              </select>
            </label>{/if}
          {#if catalogSelection.destinationArtifactKind}<div class="space-y-1">
              <span class="block text-xs text-bambu-gray">{$t('slice.destination.label', 'Output')}</span>
              <p class="text-sm text-white">
                {catalogSelection.destinationArtifactKind === 'klipper_gcode'
                  ? $t('slice.destination.klipper', 'Klipper G-code')
                  : $t('slice.destination.bambu', 'Bambu 3MF')}
              </p>
            </div>{/if}
          {#if filamentReqsQuery.loading}<FilamentAnalysisSpinner
              requestId={previewRequestId}
              sourceName={source.filename}
            />{/if}
        {/if}

        {#if filamentReqsQuery.error}<div role="alert" class="text-red-400 text-sm">
            {String(filamentReqsQuery.error)}
            <button class="underline" onclick={filamentReqsQuery.refresh}>{$t('common.retry')}</button>
          </div>{/if}
        {#if errorMessage}<div
            class="text-sm text-red-700 dark:text-red-400 bg-red-900/20 border border-red-900/40 rounded p-2"
            role="alert"
          >
            {errorMessage}
          </div>{/if}
      </div>

      <div
        class="flex-shrink-0 flex flex-wrap justify-end gap-2 px-4 py-3 border-t border-bambu-dark-tertiary/40"
      >
        <button
          type="button"
          onclick={onClose}
          disabled={isEnqueuing}
          class="px-3 py-1.5 text-sm rounded-md border border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray transition-colors disabled:opacity-50"
        >
          {$t('common.cancel')}
        </button>
        {#if canSliceAll}<label
            class="flex items-center gap-2 mr-auto text-sm text-bambu-gray cursor-pointer select-none"
            title={$t('slice.actionAllTitle', { count: totalPlateCount })}
          >
            <input
              type="checkbox"
              checked={sliceAllPlates}
              onchange={(e) => (sliceAllPlates = e.currentTarget.checked)}
              disabled={isEnqueuing}
              class="cursor-pointer"
            />
            {$t('slice.allPlatesToggle', { count: totalPlateCount })}
          </label>{/if}
        <button
          type="button"
          onclick={enqueue}
          disabled={!isReady || isEnqueuing}
          class="px-3 py-1.5 text-sm rounded-md bg-bambu-green hover:bg-bambu-green/90 text-bambu-dark font-medium transition-colors disabled:opacity-50 disabled:cursor-not-allowed flex items-center gap-2"
        >
          {#if isEnqueuing}
            <Loader2 class="w-4 h-4 animate-spin" />
            {$t('slice.enqueuing')}
          {:else}{sliceAllPlates
              ? $t('slice.actionAll', { count: totalPlateCount })
              : $t('slice.action')}{/if}
        </button>
      </div>
    </div>
  </div>
{/if}
