import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest';
import { withEffects } from '../withEffects.svelte';
import {
  api,
  type Printer,
  type SlicerCatalogBinding,
  type SlicerCatalogClassification,
  type SlicerCatalogProfile,
  type SlicerCatalogGroups,
} from '../../api/client';
import { useCatalogSliceSelection } from '../../svelte/pages/dispatch/catalogSliceSelection.svelte';

const classification = (
  profileId: number,
  profileType: 'process' | 'filament',
): SlicerCatalogClassification => ({
  profile_id: profileId,
  revision_id: profileId,
  profile_type: profileType,
  display_name: `${profileType} ${profileId}`,
  source: 'local',
  account_id: 1,
  account_name: null,
  stale: false,
  classification: {
    group: 'selected_printer',
    compatibility: 'match',
    readiness: 'ready',
    reason_codes: [],
    reason_details: [],
    selectable: true,
    auto_selectable: true,
    acknowledgement_required: false,
  },
});

const profile = (
  profileId: number,
  profileType: 'printer' | 'process' | 'filament',
): SlicerCatalogProfile => ({
  profile_id: profileId,
  revision_id: profileId,
  source: 'local',
  account_id: 1,
  account_name: null,
  remote_profile_id: String(profileId),
  profile_type: profileType,
  display_name: `${profileType} ${profileId}`,
  content_hash: String(profileId),
  compatibility_metadata: profileType === 'filament' ? { filament_type: 'PLA' } : {},
  tombstoned: false,
  stale: false,
  sharing_state: 'shared',
});

const binding: SlicerCatalogBinding = {
  id: 5,
  printer_id: 1,
  printer_name: 'P1S',
  profile_id: 4,
  profile_name: 'P1S 0.4',
  expected_nozzle_diameter: 0.4,
  tool_index: 0,
  default_process_profile_id: 12,
  default_filament_profile_id: 22,
  enforcement_state: 'enforced',
  is_active: true,
  confirmed_at: null,
  readiness: { state: 'ready', reason_codes: [] },
  nozzle: { status: 'confirmed', diameter: 0.4, tool_index: 0 },
};

const filamentSlots = [{ type: 'PLA', color: '' }];

const groups: SlicerCatalogGroups = {
  selected_printer: [classification(12, 'process'), classification(22, 'filament')],
  other_installed_printers: [],
  unclassified: [],
  incompatible: [],
};


function selectTarget(slots = () => filamentSlots) {
  const selection = withEffects(() => useCatalogSliceSelection({ get filamentSlots() { return slots(); } }));
  selection.setPrinterId(1);
  selection.setBindingId(5);
  return selection;
}

describe('catalog slice selection', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(api, 'getPrinters').mockResolvedValue([{ id: 1, name: 'P1S', provider: 'bambu', is_active: true } as Printer]);
    vi.spyOn(api, 'listSlicerCatalogProfiles').mockResolvedValue([
      profile(4, 'printer'),
      profile(12, 'process'),
      profile(22, 'filament'),
      profile(99, 'process'),
    ]);
    vi.spyOn(api, 'listSlicerFilamentRules').mockResolvedValue([]);
    vi.spyOn(api, 'listSlicerCatalogBindings').mockResolvedValue([binding]);
    vi.spyOn(api, 'getSlicerCatalogGroups').mockResolvedValue(groups);
    vi.spyOn(api, 'listSlicerCatalogPreferences').mockResolvedValue([]);
    vi.spyOn(api, 'getAssignments').mockResolvedValue([]);
    vi.spyOn(api, 'getSpoolmanSlotAssignments').mockResolvedValue([]);
    vi.spyOn(api, 'saveSlicerCatalogPreference').mockResolvedValue({
      id: 1,
      key: 'process_profile',
      value: { profile_id: 99 },
    });
  });


  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('treats metadata from an older profile revision as unverified', async () => {
    const selection = selectTarget();
    await vi.waitFor(() => expect(selection.groups).toEqual(groups));
    selection.chooseFilament(0, classification(22, 'filament'));
    expect(selection.selectionReadiness.state).toBe('ready');
    vi.mocked(api.getSlicerCatalogGroups).mockResolvedValue({
      ...groups,
      selected_printer: groups.selected_printer.map(item =>
        item.profile_id === 22 ? { ...item, revision_id: 23 } : item),
    });
    await vi.advanceTimersByTimeAsync(30_000);
    expect(selection.groups?.selected_printer.find(item => item.profile_id === 22)?.revision_id).toBe(23);
    expect(selection.selectionReadiness).toEqual({ state: 'acknowledgement_required', reason_codes: ['material_unverified'] });
    expect(selection.materialWarnings).toEqual([{ reason: 'material_unverified', slot: 1, source: 'PLA', profile: '' }]);
  });

  it('invalidates material confirmation when the project slot material changes', async () => {
    let material = $state('TPU');
    const selection = selectTarget(() => [{ type: material, color: '' }]);
    await vi.waitFor(() => expect(selection.groups).toEqual(groups));
    selection.chooseFilament(0, classification(22, 'filament'));
    expect(selection.selectionReadiness.reason_codes).toContain('material_mismatch');
    selection.setAcknowledged(true);
    expect(selection.selectionReadiness.state).toBe('ready');
    material = 'PETG';
    expect(selection.acknowledged).toBe(false);
    expect(selection.selectionReadiness.reason_codes).toContain('material_mismatch');
    expect(selection.resolvedSelection).toBeNull();
  });

  it('invalidates acknowledged evidence when the active revision changes', async () => {
    const selection = selectTarget();
    await vi.waitFor(() => expect(selection.selectionReadiness.state).toBe('ready'));
    vi.mocked(api.listSlicerCatalogBindings).mockResolvedValue([{
      ...binding,
      readiness: { state: 'acknowledgement_required', reason_codes: ['telemetry_stale'] },
      nozzle: { ...binding.nozzle, status: 'stale' },
    }]);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(selection.selectionReadiness.state).toBe('acknowledgement_required');
    selection.setAcknowledged(true);
    expect(selection.resolvedSelection).not.toBeNull();
    vi.mocked(api.getSlicerCatalogGroups).mockResolvedValue({
      ...groups,
      selected_printer: groups.selected_printer.map(item => ({ ...item, revision_id: item.revision_id + 100 })),
    });
    await vi.advanceTimersByTimeAsync(30_000);
    expect(selection.acknowledged).toBe(false);
    expect(selection.resolvedSelection).toBeNull();
  });

  it('resolves explicit profiles when binding defaults are unset', async () => {
    vi.mocked(api.listSlicerCatalogBindings).mockResolvedValue([{
      ...binding,
      default_process_profile_id: null,
      default_filament_profile_id: null,
      readiness: { state: 'blocked', reason_codes: ['default_unavailable'] },
    }]);
    const selection = selectTarget();
    await vi.waitFor(() => expect(selection.groups).toEqual(groups));
    selection.chooseProcess(classification(12, 'process'));
    selection.chooseFilament(0, classification(22, 'filament'));
    expect(selection.resolvedSelection).toMatchObject({
      bindingId: 5, processProfileId: 12, filamentProfileIds: [22],
    });
    expect(selection.selectionReadiness).toEqual({ state: 'ready', reason_codes: [] });
  });

  it('blocks resolution when a selected profile has no current classification', async () => {
    const selection = selectTarget();
    await vi.waitFor(() => expect(selection.resolvedSelection).not.toBeNull());
    selection.chooseProcess(classification(99, 'process'));
    expect(selection.resolvedSelection).toBeNull();
    selection.chooseProcess(classification(12, 'process'));
    expect(selection.resolvedSelection?.processProfileId).toBe(12);
  });

  it('does not replace a manual filament with the default when it leaves the catalog', async () => {
    const saved = classification(23, 'filament');
    vi.mocked(api.getSlicerCatalogGroups).mockResolvedValueOnce({
      ...groups, selected_printer: [...groups.selected_printer, saved],
    });
    vi.mocked(api.listSlicerCatalogProfiles).mockResolvedValue([
      profile(4, 'printer'), profile(12, 'process'), profile(22, 'filament'), profile(23, 'filament'),
    ]);
    const selection = selectTarget();
    await vi.waitFor(() => expect(selection.groups).toBeDefined());
    selection.chooseFilament(0, saved);
    expect(selection.resolvedSelection?.filamentProfileIds).toEqual([23]);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(selection.resolvedSelection).toBeNull();
    selection.chooseFilament(0, classification(22, 'filament'));
    expect(selection.resolvedSelection?.filamentProfileIds).toEqual([22]);
  });
});
