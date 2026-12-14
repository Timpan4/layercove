import { untrack } from 'svelte';
import {
  api,
  type Archive,
  type LibraryFile,
  type SliceJobState,
  type SliceRequest,
  type SlicerModelObjectState,
  type SlicerModelTransform,
  type SlicerSchemaOption,
} from '../../../api/client';
import { parseSlicerBed } from '../../../utils/slicerBed';
import type { WorkbenchSource } from '../../../features/slicer-workbench/source';
import { type ArchivePlatesResponse, type LibraryFilePlatesResponse } from '../../../types/plates';
import { createQuery } from '../inventory/query.svelte';
import { useSliceJobTracker as getSliceTracker } from '../dispatch/sliceJobTracker.svelte';
import { showToast } from '../../toast.svelte';
import { useCatalogSliceSelection as createCatalogSelection } from '../dispatch/catalogSliceSelection.svelte';

export type WorkbenchMode = 'simple' | 'advanced' | 'expert';

export type SettingValue = string | number | boolean | null | Array<string | number | boolean>;

export interface WorkbenchObject {
  id: string;
  name: string;
  visible: boolean;
  locked: boolean;
  transform: SlicerModelTransform;
  overrides: Record<string, SettingValue>;
}

const identityTransform = (): SlicerModelTransform => ({
  position: [0, 0, 0],
  rotation: [0, 0, 0],
  scale: [1, 1, 1],
});

function sortValue(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortValue);
  if (value && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .sort(([left], [right]) => left.localeCompare(right))
        .map(([key, child]) => [key, sortValue(child)]),
    );
  }
  return value;
}

export function normalizeWorkbenchRequest(request: SliceRequest, supportsModelState = true): Record<string, unknown> {
  const normalized: Record<string, unknown> = Object.fromEntries(
    Object.entries(request).filter(([, value]) => value !== null && value !== undefined),
  );
  if (request.arrange === false) delete normalized.arrange;
  if (request.export_3mf === false) delete normalized.export_3mf;
  if (request.destination_artifact_kind === 'bambu_3mf') delete normalized.destination_artifact_kind;
  if (request.filament_presets?.length === 0) delete normalized.filament_presets;
  if (request.process_overrides && Object.keys(request.process_overrides).length === 0) {
    delete normalized.process_overrides;
  }
  if (!supportsModelState) delete normalized.model_state;
  else if (request.model_state) {
    const modelState: Record<string, unknown> = {};
    if (request.model_state.objects.length > 0) {
      modelState.objects = request.model_state.objects.map((object) => ({
        id: object.id,
        ...(object.transform ? { transform: object.transform } : {}),
        ...(object.overrides && Object.keys(object.overrides).length > 0
          ? { overrides: object.overrides }
          : {}),
      }));
    }
    if (request.model_state.hidden_object_ids.length > 0) {
      modelState.hidden_object_ids = request.model_state.hidden_object_ids;
    }
    if (request.model_state.lay_flat_object_ids.length > 0) {
      modelState.lay_flat_object_ids = request.model_state.lay_flat_object_ids;
    }
    if (request.model_state.arrange) modelState.arrange = true;
    if (Object.keys(modelState).length > 0) normalized.model_state = modelState;
    else delete normalized.model_state;
  }
  return normalized;
}

export function canonicalRequest(request: SliceRequest): string {
  return JSON.stringify(sortValue(normalizeWorkbenchRequest(request)));
}

export function shouldRefreshSlicerSchema(
  jobState: Pick<SliceJobState, 'status' | 'error_code'> | undefined,
): boolean {
  return jobState?.status === 'failed' && jobState.error_code === 'slicer_schema_mismatch';
}

async function sha256(value: string): Promise<string> {
  const bytes = new TextEncoder().encode(value);
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}
export function createWorkbench(source: WorkbenchSource, initialJobId: number | null) {
  let mode = $state<WorkbenchMode>('simple');
  let settingsView = $state<'global' | 'objects'>('global');
  let selectedPlate = $state<number | null>(null);
  let bedType = $state<string | null>(null);
  let processHistory = $state<{
    past: Array<Record<string, SettingValue>>;
    present: Record<string, SettingValue>;
    future: Array<Record<string, SettingValue>>;
    editingKey: string | null;
  }>({ past: [], present: {}, future: [], editingKey: null });
  const processOverrides = $derived(processHistory.present);
  let objects = $state<WorkbenchObject[]>([]);
  let arrange = $state(true);
  let layFlatObjectIds = $state<string[]>([]);
  let selectedObjectId = $state<string | null>(null);
  const { trackJob, jobStates, activeJobs, isCurrentSession } = getSliceTracker();
  let jobId = $state<number | null>(initialJobId);
  const plateJobs = new Map<number | null, number>();
  function displayJob(id: number | null) {
    jobId = id;
    const url = new URL(location.href);
    if (id === null) url.searchParams.delete('job');
    else url.searchParams.set('job', String(id));
    history.replaceState(history.state, '', url);
  }
  let requestedJob = $state<number | null>(null);
  let submitting = $state(false);
  let requestFingerprint = $state<string | null>(null);
  const refreshedSchemaJobs = new Set<number>();
  const capabilitiesQueryObserver = createQuery(() => ({
    queryKey: ['slicer-capabilities'],
    queryFn: api.getSlicerCapabilities,
    retry: false,
  }));
  const capabilitiesQuery = $derived(capabilitiesQueryObserver.current);
  const schemaQueryObserver = createQuery(() => ({
    queryKey: ['slicer-process-schema', capabilitiesQuery.data?.schema_hash],
    queryFn: () => api.getSlicerProcessSchema(),
    enabled: capabilitiesQuery.data?.capabilities?.process_schema === true,
    retry: false,
  }));
  const schemaQuery = $derived(schemaQueryObserver.current);
  const sourceQueryObserver = createQuery<Archive | LibraryFile>(() => ({
    queryKey: ['slicer-source', source.kind, source.id],
    queryFn: async () =>
      source.kind === 'libraryFile' ? await api.getLibraryFile(source.id) : await api.getArchive(source.id),
    retry: false,
  }));
  const sourceQuery = $derived(sourceQueryObserver.current);
  const platesQueryObserver = createQuery<ArchivePlatesResponse | LibraryFilePlatesResponse>(() => ({
    queryKey: ['slicer-plates', source.kind, source.id],
    queryFn: async () =>
      source.kind === 'libraryFile'
        ? await api.getLibraryFilePlates(source.id)
        : await api.getArchivePlates(source.id),
    retry: false,
  }));
  const platesQuery = $derived(platesQueryObserver.current);
  const selectedPlateMetadata = $derived.by(
    () =>
      platesQuery.data?.plates.find((plate) => plate.index === selectedPlate) ??
      platesQuery.data?.plates[0] ??
      null,
  );
  const embeddedProcess = $derived(platesQuery.data?.embedded_process ?? null);
  // Unsliced 3MFs have no per-plate usage. Orca still needs every project
  // slot in order, including slots unused by the selected plate.
  const needsRequirements = $derived(
    platesQuery.isSuccess && (platesQuery.data.filename ?? sourceQuery.data?.filename)?.toLowerCase().endsWith('.3mf')
      && !selectedPlateMetadata?.filaments?.length,
  );
  const requirementsObserver = createQuery(() => {
    const plate = selectedPlateMetadata?.index;
    return {
      queryKey: ['slicer-filaments', source.kind, source.id, plate],
      enabled: !!needsRequirements,
      queryFn: async () => {
        const result = source.kind === 'libraryFile'
          ? await api.getLibraryFileFilamentRequirements(source.id, plate)
          : await api.getArchiveFilamentRequirements(source.id, plate);
        return result.filaments;
      },
      retry: false,
    };
  });
  const requirements = $derived(requirementsObserver.current);
  const filamentSlots = $derived.by(() => {
    const slots = needsRequirements ? requirements.data : selectedPlateMetadata?.filaments ?? [];
    if (!slots) return [];
    return slots.length > 0 ? slots : [{ slot_id: 1, type: '', color: '', used_in_plate: true }];
  });
  const catalogSelection = createCatalogSelection({
    get filamentSlots() {
      return filamentSlots;
    },
    get embeddedProcess() {
      return embeddedProcess;
    },
  });
  // Build plate names are Bambu-only; Klipper output ignores bed_type (as in SliceModal).
  const showBedType = $derived(catalogSelection.destinationArtifactKind === 'bambu_3mf');
  $effect(() => {
    if (selectedPlate === null && platesQuery.data?.plates[0]) {
      selectedPlate = platesQuery.data.plates[0].index;
    }
  });
  // Refetching unchanged plate metadata must not reset explicit placement choices.
  const objectIdentity = $derived(
    JSON.stringify({
      plate: selectedPlateMetadata?.index,
      objects: (selectedPlateMetadata?.object_ids ?? []).map((id, index) => ({
        id,
        name: selectedPlateMetadata?.objects[index] ?? `Object ${id}`,
      })),
    }),
  );
  // A plate owns its edits. Keep the matching object list in the key so a
  // refreshed file cannot inherit transforms for a different set of parts.
  const drafts = new Map<string, {
    objects: WorkbenchObject[];
    selectedObjectId: string | null;
    layFlatObjectIds: string[];
    arrange: boolean;
    history: typeof processHistory;
  }>();
  let activeIdentity: string | undefined;
  $effect(() => {
    const identity = objectIdentity;
    if (activeIdentity) {
      drafts.set(activeIdentity, untrack(() => ({
        objects, selectedObjectId, layFlatObjectIds, arrange, history: processHistory,
      })));
    }
    activeIdentity = identity;
    const saved = drafts.get(identity);
    processHistory = saved?.history ?? { past: [], present: {}, future: [], editingKey: null };
    if (saved) {
      ({ objects, selectedObjectId, layFlatObjectIds, arrange } = saved);
      return;
    }
    const initial = JSON.parse(objectIdentity) as { objects: Array<{ id: string; name: string }> };
    objects = initial.objects.map(({ id, name }) => ({
      id,
      name,
      visible: true,
      locked: false,
      transform: identityTransform(),
      overrides: {},
    }));
    selectedObjectId = initial.objects[0]?.id ?? null;
    layFlatObjectIds = [];
    arrange = true;
  });
  const printerRevisionId = $derived(catalogSelection.selectedPrinterProfile?.revision_id);
  const printerProfileQueryObserver = createQuery(() => ({
    queryKey: ['slicerCatalogRevision', printerRevisionId],
    queryFn: () => api.getSlicerCatalogRevision(printerRevisionId!),
    enabled: printerRevisionId !== undefined,
    retry: false,
  }));
  const printerProfileQuery = $derived(printerProfileQueryObserver.current);
  const bedGeometry = $derived.by(() =>
    parseSlicerBed(printerProfileQuery.data?.bed_content ?? printerProfileQuery.data?.content),
  );
  const buildVolume = $derived(bedGeometry.bed);
  const processProfileQueryObserver = createQuery(() => ({
    queryKey: [
      'slicer-resolved-process',
      catalogSelection.selectedProcessPreset?.source,
      catalogSelection.selectedProcessPreset?.id,
    ],
    queryFn: () => api.getResolvedSlicerProfile('process', catalogSelection.selectedProcessPreset!),
    enabled: catalogSelection.selectedProcessPreset !== null,
    retry: false,
  }));
  const processProfileQuery = $derived(processProfileQueryObserver.current);
  const sourceName = $derived(sourceQuery.data?.print_name || sourceQuery.data?.filename || '');
  $effect(() => {
    const id = jobId,
      name = sourceName;
    if (id !== null && name) {
      // Only the route's identity should start polling. Changes inside the shared tracker must not re-enqueue a terminal job.
      untrack(() => {
        if (!jobStates[id]) trackJob(id, source.kind, name);
      });
      requestedJob = id;
    }
  });
  const supportsModelState = $derived(capabilitiesQuery.data?.capabilities?.model_state === true);
  const request = $derived.by<SliceRequest | null>(() => {
    const schemaHash = schemaQuery.data?.schema_hash;
    const catalog = catalogSelection.resolvedSelection;
    if (!schemaHash || !catalog || !platesQuery.isSuccess || !filamentSlots.length) return null;
    const modelObjects: SlicerModelObjectState[] = objects.map((object) => ({
      id: object.id,
      ...(JSON.stringify(object.transform) === JSON.stringify(identityTransform())
        ? {}
        : { transform: object.transform }),
      ...(Object.keys(object.overrides).length > 0 ? { overrides: object.overrides } : {}),
    }));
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
      ...(selectedPlate !== null ? { plate: selectedPlate } : {}),
      ...(showBedType && bedType ? { bed_type: bedType } : {}),
      schema_hash: schemaHash,
      ...(Object.keys(processOverrides).length > 0 ? { process_overrides: processOverrides } : {}),
      ...(supportsModelState && (modelObjects.length > 0 || layFlatObjectIds.length > 0)
        ? {
            model_state: {
              objects: modelObjects,
              hidden_object_ids: objects.filter((object) => !object.visible).map((object) => object.id),
              lay_flat_object_ids: layFlatObjectIds,
              arrange: false,
            },
          }
        : {}),
    };
  });
  $effect(() => {
    let cancelled = false;
    requestFingerprint = null;
    if (!request || !crypto.subtle) return;
    void sha256(canonicalRequest(request))
      .then((fingerprint) => {
        if (!cancelled) requestFingerprint = fingerprint;
      })
      .catch(() => {
        // A failed fingerprint leaves the saved preview stale and printing disabled.
        if (!cancelled) requestFingerprint = null;
      });
    return () => {
      cancelled = true;
    };
  });
  const updateProcessOverride = (key: string, value: SettingValue | undefined) => {
    const baseValue = processProfileQuery.data?.values[key] ?? schemaQuery.data?.samples[key];
    const { past, present, editingKey } = processHistory;
    const next = { ...present };
    if (value === undefined || JSON.stringify(value) === JSON.stringify(baseValue)) delete next[key];
    else next[key] = value;
    if (JSON.stringify(next) === JSON.stringify(present)) return;
    const previous = editingKey === key ? past : [...past, present];
    // Coalesce keystrokes in one field, dropping edits that restore the old value.
    processHistory =
      JSON.stringify(next) === JSON.stringify(previous.at(-1))
        ? { past: previous.slice(0, -1), present: next, future: [], editingKey: null }
        : { past: previous, present: next, future: [], editingKey: key };
  };
  const finishProcessEdit = () => {
    processHistory =
      processHistory.editingKey === null ? processHistory : { ...processHistory, editingKey: null };
  };
  const undo = () => {
    processHistory =
      processHistory.past.length === 0
        ? processHistory
        : {
            past: processHistory.past.slice(0, -1),
            present: processHistory.past[processHistory.past.length - 1],
            future: [processHistory.present, ...processHistory.future],
            editingKey: null,
          };
  };
  const redo = () => {
    processHistory =
      processHistory.future.length === 0
        ? processHistory
        : {
            past: [...processHistory.past, processHistory.present],
            present: processHistory.future[0],
            future: processHistory.future.slice(1),
            editingKey: null,
          };
  };
  const updateObject = (id: string, update: Partial<WorkbenchObject>) => {
    if (update.transform) arrange = false; // Do not discard an explicit placement on the next slice.
    objects = objects.map((object) => (object.id === id ? { ...object, ...update } : object));
  };
  const enqueue = async (sliceRequest: SliceRequest, sourceOverride = source) => {
    // The user can change plates while the enqueue request is in flight.
    const submittedPlate = selectedPlate;
    const response =
      sourceOverride.kind === 'libraryFile'
        ? await api.sliceLibraryFile(sourceOverride.id, sliceRequest)
        : await api.sliceArchive(sourceOverride.id, sliceRequest);
    if (!isCurrentSession()) return;
    plateJobs.set(submittedPlate, response.job_id);
    trackJob(response.job_id, sourceOverride.kind, sourceName);
    if (submittedPlate === selectedPlate) displayJob(response.job_id);
  };
  const slice = async () => {
    if (!request || !sourceName || submitting) return;
    submitting = true;
    try {
      await enqueue(request);
    } catch (error) {
      if (isCurrentSession()) showToast(error instanceof Error ? error.message : 'Could not start slicing.', 'error');
    } finally {
      submitting = false;
    }
  };
  const jobState = $derived(jobId === null ? undefined : jobStates[jobId]);
  // The shared tracker removes a job without a terminal result on a 404.
  const jobMissing = $derived(
    jobId !== null && requestedJob === jobId && !jobState && !activeJobs.some((job) => job.id === jobId),
  );
  $effect(() => {
    if (jobId === null || !shouldRefreshSlicerSchema(jobState) || refreshedSchemaJobs.has(jobId)) return;
    refreshedSchemaJobs.add(jobId);
    void api
      .getSlicerProcessSchema(true)
      .then(() => Promise.all([capabilitiesQuery.refetch(), schemaQuery.refetch()]))
      .catch(() => undefined);
  });
  const previewStale = $derived(
    jobState?.status === 'completed'
      ? !requestFingerprint || jobState.request_fingerprint !== requestFingerprint
      : false,
  );
  const result = $derived(jobState?.status === 'completed' ? jobState.result : undefined);
  const previewUrl = $derived(
    result && 'library_file_id' in result
      ? api.getLibraryFileGcodeUrl(result.library_file_id)
      : result && 'archive_id' in result
        ? api.getArchiveGcode(result.archive_id)
        : null,
  );
  const schemaOptions = $derived.by(
    () =>
      new Map<string, SlicerSchemaOption>(
        (schemaQuery.data?.options ?? []).map((option) => [option.key, option]),
      ),
  );
  return {
    get capabilitiesQuery() {
      return capabilitiesQuery;
    },
    get schemaQuery() {
      return schemaQuery;
    },
    get sourceQuery() {
      return sourceQuery;
    },
    get platesQuery() {
      return platesQuery;
    },
    get filamentRequirements() {
      return needsRequirements ? requirements : null;
    },
    catalogSelection,
    get filamentSlots() {
      return filamentSlots;
    },
    get processProfileQuery() {
      return processProfileQuery;
    },
    get printerProfileQuery() {
      return printerProfileQuery;
    },
    get buildVolume() {
      return buildVolume;
    },
    get bedGeometry() {
      return bedGeometry;
    },
    get sourceName() {
      return sourceName;
    },
    get bedType() {
      return bedType;
    },
    setBedType(next: typeof bedType) {
      bedType = next;
    },
    get selectedPlate() {
      return selectedPlate;
    },
    setSelectedPlate(next: typeof selectedPlate) {
      if (next === selectedPlate) return;
      selectedPlate = next;
      displayJob(plateJobs.get(next) ?? null);
    },
    get selectedPlateMetadata() {
      return selectedPlateMetadata;
    },
    get mode() {
      return mode;
    },
    setMode(next: typeof mode) {
      mode = next;
    },
    get settingsView() {
      return settingsView;
    },
    setSettingsView(next: typeof settingsView) {
      settingsView = next;
    },
    get processOverrides() {
      return processOverrides;
    },
    get canUndo() {
      return processHistory.past.length > 0;
    },
    get canRedo() {
      return processHistory.future.length > 0;
    },
    undo,
    redo,
    finishProcessEdit,
    updateProcessOverride,
    get objects() {
      return objects;
    },
    updateObject,
    get selectedObjectId() {
      return selectedObjectId;
    },
    setSelectedObjectId(next: typeof selectedObjectId) {
      selectedObjectId = next;
    },
    get arrange() {
      return arrange;
    },
    setArrange(next: typeof arrange) {
      arrange = next;
    },
    get layFlatObjectIds() {
      return layFlatObjectIds;
    },
    setLayFlatObjectIds(next: typeof layFlatObjectIds) {
      layFlatObjectIds = next;
    },
    get schemaOptions() {
      return schemaOptions;
    },
    get request() {
      return request;
    },
    get requestFingerprint() {
      return requestFingerprint;
    },
    enqueue,
    slice,
    get jobId() {
      return jobId;
    },
    get jobMissing() {
      return jobMissing;
    },
    get submitting() {
      return submitting;
    },
    get jobState() {
      return jobState;
    },
    get result() {
      return result;
    },
    get previewUrl() {
      return previewUrl;
    },
    get previewStale() {
      return previewStale;
    },
    get canPrint() {
      return !submitting && !!result && !previewStale;
    },
    get modelUrl() {
      return source.kind === 'libraryFile'
        ? api.getLibraryFileDownloadUrl(source.id)
        : api.getArchiveDownload(source.id);
    },
  };
}
