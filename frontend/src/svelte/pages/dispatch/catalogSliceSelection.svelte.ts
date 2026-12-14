import {
  api,
  type PresetRef,
  type SlicerCatalogClassification,
  type SlicerCatalogProfile,
} from '../../../api/client';
import {
  catalogClassification,
  catalogClassifications,
  catalogMaterialWarnings,
  catalogSelectionReadiness,
  pickCatalogFilament,
  pickCatalogProcess,
  selectableCatalogProfile,
  type CatalogProfileChoice,
} from '../../../utils/catalogSliceSelection';
import { canonicalFilamentType } from '../../../utils/amsHelpers';
import { resource } from './resource.svelte';
import type { CatalogSelectionInput, ResolvedCatalogSliceSelection } from './types';
export type { CatalogFilamentSlot, CatalogSelectionInput, ResolvedCatalogSliceSelection } from './types';

function preferenceProfileId(
  preferences: Array<{ key: string; value: { profile_id: number } }> | undefined,
  key: 'process_profile' | 'filament_profile',
) {
  return preferences?.find((preference) => preference.key === key)?.value.profile_id ?? null;
}

function preset(profile?: SlicerCatalogProfile): PresetRef | null {
  return profile ? { source: profile.source, id: profile.remote_profile_id } : null;
}

export function useCatalogSliceSelection(input: CatalogSelectionInput) {
  let printerId = $state<number | null>(null);
  let bindingId = $state<number | null>(null);
  let manualProcess = $state<CatalogProfileChoice | null>(null);
  let manualFilaments = $state<Record<number, CatalogProfileChoice>>({});
  let acknowledgementKey = $state<string | null>(null);
  let preferenceError = $state<Error>();
  const filamentSlots = $derived(input.filamentSlots);
  const printers = resource(() => true, () => api.getPrinters());
  const profiles = resource(() => true, () => api.listSlicerCatalogProfiles());
  const rules = resource(() => true, () => api.listSlicerFilamentRules());
  const bindings = resource(() => true, () => api.listSlicerCatalogBindings(), 30_000);
  const groupsQuery = resource(
    () => printerId !== null && bindingId !== null ? { printerId, bindingId } : null,
    key => api.getSlicerCatalogGroups(key.printerId, key.bindingId),
    30_000,
  );
  const preferences = resource(() => bindingId, id => api.listSlicerCatalogPreferences(id));
  const assignments = resource(() => printerId, id => api.getAssignments(id));
  const spoolman = resource(() => printerId, id => api.getSpoolmanSlotAssignments(id));
  const groups = $derived(groupsQuery.data);
  const allClassifications = $derived(catalogClassifications(groups));
  const catalogProfiles = $derived(profiles.data);
  const profileMap = $derived(new Map(catalogProfiles?.map(profile => [profile.profile_id, profile])));
  const classificationMap = $derived(new Map(allClassifications.map(profile => [profile.profile_id, profile])));
  const printerBindings = $derived(bindings.data ?? []);
  const activePrinters = $derived(printers.data?.filter(p => p.is_active) ?? []);
  const activeBindings = $derived(printerBindings.filter(b => b.is_active && b.printer_id === printerId));
  const selectedBinding = $derived(activeBindings.find(b => b.id === bindingId) ?? null);
  const provider = $derived(activePrinters.find(p => p.id === printerId)?.provider);
  const destinationArtifactKind = $derived(provider === 'moonraker' ? 'klipper_gcode' as const
    : provider === 'bambu' ? 'bambu_3mf' as const : null);
  const loadedFilamentMaterials = $derived([...new Set((assignments.data ?? [])
    .filter(assignment => assignment.spool && !assignment.pending_config)
    .map(assignment => canonicalFilamentType(assignment.spool?.material)).filter(Boolean))]);

  function setPrinterId(id: number | null) {
    printerId = id;
    setBindingId(null);
  }

  function setBindingId(id: number | null) {
    bindingId = id;
    manualProcess = null;
    manualFilaments = {};
    acknowledgementKey = null;
    preferenceError = undefined;
  }

  $effect(() => {
    if (!bindings.data || printerId === null) return;
    if (bindingId !== null && !selectedBinding) setBindingId(null);
    else if (bindingId === null && activeBindings.length === 1 && activeBindings[0].confirmed_at) {
      setBindingId(activeBindings[0].id);
    }
  });

  // Refresh metadata once per different revision conflict, even if the server
  // has not yet published a matching revision on the profiles endpoint.
  let lastMismatch = '';
  $effect(() => {
    const mismatch = allClassifications.flatMap(item => {
      const current = profileMap.get(item.profile_id);
      return current && current.revision_id !== item.revision_id
        ? [`${item.profile_id}:${current.revision_id}:${item.revision_id}`] : [];
    }).join('|');
    if (mismatch && mismatch !== lastMismatch) void profiles.refresh();
    lastMismatch = mismatch;
  });

  function validManual(choice: CatalogProfileChoice) {
    const item = classificationMap.get(choice.id);
    return item && selectableCatalogProfile(item) ? choice : null;
  }

  // A stale manual choice requires a new selection. Never silently substitute
  // a different process or material when classifications refresh.
  const processChoice = $derived.by(() => {
    if (!selectedBinding || !groups) return null;
    if (manualProcess) return validManual(manualProcess);
    return pickCatalogProcess(groups, input.embeddedProcess,
      preferenceProfileId(preferences.data, 'process_profile'), selectedBinding.default_process_profile_id);
  });
  const slotChoices = $derived(filamentSlots.map((slot, index) => {
    if (!groups || !selectedBinding) return null;
    if (manualFilaments[index]) return validManual(manualFilaments[index]);
    return pickCatalogFilament(groups, catalogProfiles ?? [],
      rules.data ?? [], selectedBinding, slot, assignments.data ?? [], spoolman.data ?? [],
      preferenceProfileId(preferences.data, 'filament_profile'));
  }));

  // Keep the full Orca slot order while letting a single active material
  // choice cover redundant, verified-unused slots of the same material.
  const sharedSlot = $derived.by(() => {
    const active = filamentSlots.flatMap((slot, i) => slot.used_in_plate === false ? [] : [i]);
    if (active.length !== 1) return null;
    const index = active[0];
    const material = canonicalFilamentType(filamentSlots[index].type);
    if (!material) return null;
    return { material, choice: slotChoices[index] };
  });
  const mirrorsActiveSlot = $derived(filamentSlots.map(slot => Boolean(
    sharedSlot && slot.used_in_plate === false && canonicalFilamentType(slot.type) === sharedSlot.material
  )));
  const filamentChoices = $derived(slotChoices.map((original, i) =>
    sharedSlot && mirrorsActiveSlot[i] ? sharedSlot.choice : original));

  async function remember(profileId: number, type: 'process' | 'filament') {
    const id = bindingId;
    if (id === null) return;
    preferenceError = undefined;
    try {
      await api.saveSlicerCatalogPreference(id, profileId, type);
    } catch (error) {
      if (id === bindingId) preferenceError = error instanceof Error ? error : new Error(String(error));
    }
  }

  function chooseProcess(profile: SlicerCatalogClassification) {
    if (!selectableCatalogProfile(profile)) return;
    manualProcess = { id: profile.profile_id, reason: 'manual', manual: true };
    acknowledgementKey = null;
    void remember(profile.profile_id, 'process');
  }

  function chooseFilament(index: number, profile: SlicerCatalogClassification) {
    if (!selectableCatalogProfile(profile)) return;
    manualFilaments[index] = { id: profile.profile_id, reason: 'manual', manual: true };
    acknowledgementKey = null;
    void remember(profile.profile_id, 'filament');
  }

  async function selectSavedFilament(index: number, profileId: number) {
    const target = bindingId;
    await Promise.all([profiles.refresh(), groupsQuery.refresh()]);
    if (target === null || target !== bindingId) throw new Error('Choose the target printer before using the saved profile.');
    if (profiles.error || groupsQuery.error) throw profiles.error ?? groupsQuery.error;
    const profile = catalogClassification(groupsQuery.data, profileId);
    if (!profile || !selectableCatalogProfile(profile)) {
      throw new Error('Profile saved, but it is not selectable for this printer. Check its compatibility in Settings.');
    }
    chooseFilament(index, profile);
  }

  const process = $derived(processChoice ? classificationMap.get(processChoice.id) : undefined);
  const filaments = $derived(filamentChoices.map(choice => choice && classificationMap.get(choice.id)));
  const selectedFilamentProfiles = $derived(filamentChoices.map(choice => choice ? profileMap.get(choice.id) : undefined));
  const materialWarnings = $derived(catalogMaterialWarnings(filamentSlots, selectedFilamentProfiles,
    filaments.map(item => item?.revision_id)).filter(warning => !mirrorsActiveSlot[warning.slot - 1]));
  const unconfirmed = $derived(catalogSelectionReadiness({
    binding: selectedBinding, process, filaments, filamentCount: filamentSlots.length, materialWarnings,
    unavailable: Boolean(profiles.error || bindings.error || groupsQuery.error),
  }));
  // An acknowledgement is valid only for the precise evidence the user saw.
  const context = $derived(JSON.stringify({
    binding: selectedBinding,
    profiles: [process, ...filaments].map(p => p && [p.profile_id, p.revision_id, p.classification]),
    materials: filamentSlots.map((slot, index) => [slot.slot_id ?? index + 1, slot.type,
      selectedFilamentProfiles[index]?.revision_id, selectedFilamentProfiles[index]?.compatibility_metadata]),
  }));
  const acknowledged = $derived(acknowledgementKey === context);
  function setAcknowledged(value: boolean) {
    acknowledgementKey = value ? context : null;
  }
  const needsAcknowledgement = $derived(unconfirmed.state === 'acknowledgement_required');
  const acknowledgementReasons = $derived(needsAcknowledgement ? unconfirmed.reason_codes : []);
  const selectionReadiness = $derived(acknowledged && needsAcknowledgement
    ? { state: 'ready' as const, reason_codes: [] } : unconfirmed);

  const equivalents = $derived(filamentSlots.map((slot, index) => {
    const item = filaments[index];
    // Group by the original material so a replacement can be applied across
    // matching slots without touching other materials in the project.
    const material = canonicalFilamentType(slot.type);
    if (!item || !selectableCatalogProfile(item) || !material || slot.used_in_plate === false
      || item.revision_id !== selectedFilamentProfiles[index]?.revision_id) return [];
    return filamentSlots.flatMap((candidate, i) => candidate.used_in_plate !== false
      && canonicalFilamentType(candidate.type) === material && filamentChoices[i]?.id !== item.profile_id ? [i] : []);
  }));
  const equivalentFilamentSlotCounts = $derived(equivalents.map(slots => slots.length));
  function applyFilamentToEquivalentSlots(index: number) {
    const choice = filamentChoices[index];
    if (!choice || !equivalents[index]?.length) return;
    for (const i of [index, ...equivalents[index]]) {
      manualFilaments[i] = { id: choice.id, reason: 'manual', manual: true };
    }
    acknowledgementKey = null;
  }

  const selectedPrinterProfile = $derived(selectedBinding ? profileMap.get(selectedBinding.profile_id) : undefined);
  const selectedPrinterPreset = $derived(preset(selectedPrinterProfile));
  const selectedProcessPreset = $derived(preset(processChoice ? profileMap.get(processChoice.id) : undefined));
  const selectedFilamentPresets = $derived(selectedFilamentProfiles.map(preset));

  function evidence(choice: CatalogProfileChoice, profile: SlicerCatalogClassification) {
    return {
      profile_id: choice.id, revision_id: profile.revision_id, reason: choice.reason,
      group: profile.classification.group, reason_codes: profile.classification.reason_codes,
    };
  }

  const resolvedSelection = $derived.by((): ResolvedCatalogSliceSelection | null => {
    if (printerId === null || !destinationArtifactKind || !selectedBinding || !processChoice
      || selectionReadiness.state !== 'ready' || !selectedPrinterPreset || !selectedProcessPreset
      || !process || !selectableCatalogProfile(process)) return null;
    const filamentPresets: PresetRef[] = [];
    const filamentEvidence = [];
    for (const [i, choice] of filamentChoices.entries()) {
      const item = filaments[i];
      const ref = selectedFilamentPresets[i];
      if (!choice || !item || !ref || !selectableCatalogProfile(item)) return null;
      filamentPresets.push(ref);
      filamentEvidence.push({ slot_id: filamentSlots[i].slot_id ?? i + 1, ...evidence(choice, item) });
    }
    return {
      destinationArtifactKind, printerId, bindingId: selectedBinding.id, processProfileId: processChoice.id,
      filamentProfileIds: filamentEvidence.map(item => item.profile_id),
      printerPreset: selectedPrinterPreset, processPreset: selectedProcessPreset, filamentPresets,
      acknowledgement: needsAcknowledgement ? { confirmed: true, reason_codes: acknowledgementReasons } : null,
      evidence: {
        printer_revision_id: selectedPrinterProfile?.revision_id, process: evidence(processChoice, process),
        filaments: filamentEvidence, binding_readiness: selectedBinding.readiness,
        selection_readiness: selectionReadiness, nozzle: selectedBinding.nozzle,
      },
    };
  });
  const loading = $derived(printers.loading || profiles.loading || (printerId !== null && bindings.loading) || groupsQuery.loading);
  const error = $derived(printers.error ?? profiles.error ?? bindings.error ?? groupsQuery.error ?? rules.error);

  return {
    setPrinterId, setBindingId, chooseProcess, chooseFilament, applyFilamentToEquivalentSlots, selectSavedFilament, setAcknowledged,
    get activePrinters() { return activePrinters; },
    get activeBindings() { return activeBindings; },
    get printerBindings() { return printerBindings; },
    get destinationArtifactKind() { return destinationArtifactKind; },
    get loadedFilamentMaterials() { return loadedFilamentMaterials; },
    get printerId() { return printerId; },
    get bindingId() { return bindingId; },
    get selectedBinding() { return selectedBinding; },
    get groups() { return groups; },
    get catalogProfiles() { return catalogProfiles; },
    get allClassifications() { return allClassifications; },
    get processChoice() { return processChoice; },
    get filamentChoices() { return filamentChoices; },
    get sharedMaterial() { return sharedSlot?.material; },
    get selectedPrinterPreset() { return selectedPrinterPreset; },
    get selectedPrinterProfile() { return selectedPrinterProfile; },
    get selectedFilamentProfiles() { return selectedFilamentProfiles; },
    get equivalentFilamentSlotCounts() { return equivalentFilamentSlotCounts; },
    get selectedProcessPreset() { return selectedProcessPreset; },
    get selectedFilamentPresets() { return selectedFilamentPresets; },
    get acknowledged() { return acknowledged; },
    get needsAcknowledgement() { return needsAcknowledgement; },
    get acknowledgementReasons() { return acknowledgementReasons; },
    get materialWarnings() { return materialWarnings; },
    get resolvedSelection() { return resolvedSelection; },
    get selectionReadiness() { return selectionReadiness; },
    get loading() { return loading; },
    get error() { return error; },
    get preferenceError() { return preferenceError; },
  };
}

export type CatalogSliceSelectionState = ReturnType<typeof useCatalogSliceSelection>;
