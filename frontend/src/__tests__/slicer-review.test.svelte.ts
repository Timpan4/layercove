import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { writable } from 'svelte/store';
import { ApiError, api } from '../api/client';
import { queryClient } from '../svelte/pages/inventory/query.svelte';
import { url } from '../svelte/router';
import { showToast } from '../svelte/toast.svelte';
import Guided from '../svelte/pages/GuidedCalibration.svelte';
import Confirm from '../svelte/pages/slicer/ConfirmModal.svelte';
import Preset from '../svelte/pages/slicer/CreatePresetModal.svelte';
import History from '../svelte/pages/slicer/HistoricalReslice.svelte';
import KCard from '../svelte/pages/slicer/KProfileCard.svelte';
import KModal from '../svelte/pages/slicer/KProfileModal.svelte';
import KView from '../svelte/pages/slicer/KProfilesView.svelte';
import { parseVendorFromName } from '../svelte/pages/slicer/localProfiles';
import { extractMetadata } from '../svelte/pages/slicer/orcaProfiles';
import Cloud from '../svelte/pages/slicer/OrcaCloudView.svelte';
import Profiles from '../svelte/pages/slicer/OrcaCloudProfilesView.svelte';
import Detail from '../svelte/pages/slicer/OrcaPresetDetailModal.svelte';
import Saved from '../svelte/pages/slicer/SavedSliceResult.svelte';
import Scroll from '../svelte/pages/slicer/ScrollToTop.svelte';
import Catalog from '../svelte/pages/slicer/SlicerCatalogAdmin.svelte';
import Sidebar from '../svelte/pages/slicer/SlicerSettingsSidebar.svelte';
import Templates from '../svelte/pages/slicer/TemplatesModal.svelte';

vi.mock('../svelte/auth.svelte', () => ({ auth: { user: { id: 1 }, authEnabled: true }, hasPermission: () => true }));
vi.mock('../svelte/router', async () => ({ url: (await import('svelte/store')).writable(new URL('http://localhost')) }));
vi.mock('../svelte/toast.svelte', () => ({ showToast: vi.fn() }));
vi.mock('../svelte/i18n', async () => ({ t: (await import('svelte/store')).readable((key: string) => key) }));

const target = document.body;
let mounted: Record<string, unknown> | undefined;
const t = (key: string) => key;
const show = (component: any, props: any = {}) => {
  mounted = mount(component, { target, props });
  flushSync();
};
const find = (selector: string) => target.querySelector<HTMLInputElement>(selector)!;
function button(text: string) {
  return [...target.querySelectorAll('button')].find(b => b.textContent?.includes(text))!;
}
function click(text: string) {
  button(text).click();
  flushSync();
}
function change(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
}
const wait = (fn: () => void) => vi.waitFor(fn, { interval: 10, timeout: 800 });
beforeEach(() => {
  vi.stubGlobal('fetch', vi.fn(() => Promise.reject(new Error('Unexpected request'))));
  queryClient.setDefaultOptions({ queries: { retry: false, staleTime: 60000 } });
});
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  target.replaceChildren();
  queryClient.clear();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

it('contains focus when pending confirmation disables both buttons', () => {
  let loading = $state(false);
  show(Confirm, { title: 'Save', message: 'Save?', get isLoading() { return loading; } });
  loading = true;
  flushSync();
  expect(document.activeElement).toBe(find('[role=dialog]'));
  const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
  target.dispatchEvent(tab);
  expect(tab.defaultPrevented).toBe(true);
});

async function preset(setting = {}) {
  vi.spyOn(api, 'getCloudFields').mockResolvedValue({ fields: [{ key: 'enable', label: 'Enable', type: 'boolean' }] } as any);
  vi.spyOn(api, 'getCloudSettingDetail').mockResolvedValue({ setting: { enable: '1' } } as any);
  show(Preset, { t, allPresets: { filament: [{ name: 'Base', setting_id: 'base' }], process: [], printer: [] },
    initialData: { type: 'filament', name: 'Original', base_id: 'base', setting: { inherits: 'Base', ...setting } } });
  await wait(() => expect(find('[aria-label=Enable]')?.getAttribute('aria-pressed')).toBe('true'));
}
it('duplicates overrides with a valid base', async () => {
  await preset({ temperature: '220' });
  click('JSON');
  expect(JSON.parse(find('textarea').value).temperature).toBe('220');
});
it('adds an empty editable custom override', async () => {
  await preset();
  click('tabs.allFields');
  click('addCustomField');
  const input = find('[placeholder=custom_field_name]');
  change(input, 'New key');
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  flushSync();
  expect(target.textContent).toContain('new_key');
});
it('switches an inherited true value off on first click', async () => {
  await preset();
  find('[aria-label=Enable]').click();
  flushSync();
  expect(find('[aria-label=Enable]').getAttribute('aria-pressed')).toBe('false');
});
it('does not show unmodified inherited fields as removals', async () => {
  await preset();
  click('presets.compare');
  expect(target.textContent).toContain('diff.noDifferences');
});

const profile = { name: 'Example', slot_id: 23, setting_id: 'source', k_value: '0.023456', filament_id: 'PLA', nozzle_id: 'HH00-0.4', nozzle_diameter: '0.4', extruder_id: 0 };
it('announces selection and profile name', () => {
  show(KCard, { profile, selectionMode: true, isSelected: true });
  expect(find('button[aria-pressed=true]')?.getAttribute('aria-label')).toContain(profile.name);
});
it.each(['0.023456', '.'])('preserves valid K precision and blocks invalid K %s', async value => {
  const save = vi.spyOn(api, 'setKProfile').mockResolvedValue({} as any);
  show(KModal, { profile, printerId: 1, hasPermission: () => true });
  const input = find('[inputmode=decimal]');
  if (value === '.') change(input, value);
  input.dispatchEvent(new Event('blur'));
  flushSync();
  find('form').dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  await tick();
  if (value === '.') expect(save).not.toHaveBeenCalled();
  else await wait(() => expect(save.mock.calls[0]?.[1].k_value).toBe(value));
});
const printers = [1, 2].map(id => ({ id, name: 'Printer ' + id, provider: 'bambu', is_active: true }));
async function kView() {
  vi.spyOn(api, 'getPrinters').mockResolvedValue(printers as any);
  vi.spyOn(api, 'getBuiltinFilaments').mockResolvedValue([]);
  vi.spyOn(api, 'getFilamentIdMap').mockResolvedValue({} as any);
  vi.spyOn(api, 'getKProfileNotes').mockResolvedValue({} as any);
  vi.spyOn(api, 'getKProfiles').mockResolvedValue({ profiles: [profile] } as any);
  show(KView);
  await wait(() => expect(button('Example')).toBeTruthy());
}
it('creates an editable copy without source identifiers', async () => {
  await kView();
  const save = vi.spyOn(api, 'setKProfile').mockResolvedValue({} as any);
  find('[title="Copy profile"]').click();
  flushSync();
  expect(find('input[id$="-name"]').disabled).toBe(false);
  expect(button('common.delete')).toBeUndefined();
  find('form').dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  await wait(() => expect(save.mock.calls[0]?.[1].name).toContain('Copy'));
  expect(save.mock.calls[0][1]).not.toHaveProperty('slot_id');
  expect(save.mock.calls[0][1]).not.toHaveProperty('setting_id');
});
it.each(['printer', 'nozzle'])('clears K selections on %s change', async field => {
  await kView();
  click('kProfiles.select');
  click('Example');
  expect(button('kProfiles.delete').disabled).toBe(false);
  change(find('select[id$="-' + field + '"]'), field === 'printer' ? '2' : '0.6');
  expect(button('kProfiles.delete')?.disabled ?? true).toBe(true);
});
it('deletes only the profiles confirmed before the printer changed', async () => {
  await kView();
  const remove = vi.spyOn(api, 'deleteKProfile').mockResolvedValue({} as any);
  click('kProfiles.select');
  click('Example');
  click('kProfiles.delete');
  change(find('select[id$="-printer"]'), '2');
  click('common.delete');
  await wait(() => expect(remove.mock.calls[0]?.[0]).toBe(1));
});
it.each([true, false])('imports to the original target and validates complete K values (switch=%s)', async switchTarget => {
  await kView();
  const save = vi.spyOn(api, 'setKProfile').mockResolvedValue({} as any);
  const pick = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
  click('kProfiles.import');
  const picker = pick.mock.contexts[0] as HTMLInputElement;
  if (switchTarget) {
    change(find('select[id$="-printer"]'), '2');
    change(find('select[id$="-nozzle"]'), '0.6');
  }
  const profiles = (switchTarget ? ['0.1'] : ['0.12junk', 'Infinity', 0]).map(k_value => ({ name: 'PLA', filament_id: 'a', k_value }));
  Object.defineProperty(picker, 'files', { value: [{ text: async () => JSON.stringify({ profiles }) }] });
  await picker.onchange!({ target: picker } as unknown as Event);
  expect(save.mock.calls).toEqual([[1, expect.objectContaining({ nozzle_diameter: '0.4', k_value: switchTarget ? '0.100000' : '0.000000' })]]);
});

it('splits vendors on whole material tokens', () => {
  expect(parseVendorFromName('Acme Plastics PETG')).toBe('Acme Plastics');
});
it('separates nozzle from layer height', () => {
  expect(extractMetadata('Voron 0.4mm nozzle - 0.20mm Standard').layerHeight).toBe('0.20mm');
});
it.each(['PA-CF', 'PLA-CF'])('recognizes composite %s', material => {
  expect(extractMetadata('Generic ' + material).filamentType).toBe(material);
});
it('shows scroll control immediately on restored pages', () => {
  vi.stubGlobal('scrollY', 420);
  show(Scroll);
  expect(find('button')).toBeTruthy();
});

const setting = { setting_id: 'p', name: 'PLA', type: 'filament' };
const settings = { filament: [setting], process: [{ setting_id: 'q', name: 'Standard' }], printer: [] };
const scope = [1, 'user'] as const;
it('ignores hidden filament filters for process presets', () => {
  show(Profiles, { settings, t, scope });
  click('filters.filament');
  click('PLA');
  click('filters.type');
  click('filters.process');
  expect(target.textContent).toContain('Standard');
});
it('offers a retry instead of a connection picker on status failure', async () => {
  vi.spyOn(api, 'orcaCloudStatus').mockRejectedValueOnce(new Error('offline')).mockResolvedValue({ connected: false } as any);
  show(Cloud);
  await wait(() => expect(find('[role=alert]')?.textContent).toContain('offline'));
  click('orcaCloud.retry');
  await wait(() => expect(find('[role=alert]')).toBeNull());
});
async function connected() {
  vi.spyOn(api, 'orcaCloudStatus').mockResolvedValue({ connected: true, user_id: 'user', email: 'user@example.com' });
  vi.spyOn(api, 'orcaCloudListProfiles').mockResolvedValue(settings as any);
  vi.spyOn(api, 'orcaCloudGetProfile').mockResolvedValue({ setting: { value: 'private-value' } } as any);
  show(Cloud);
  await wait(() => expect(button('PLA')).toBeTruthy());
}
it('reports a rejected disconnect', async () => {
  vi.spyOn(api, 'orcaCloudLogout').mockRejectedValue(new Error('still connected'));
  await connected();
  click('orcaCloud.logout');
  await wait(() => expect(target.textContent + JSON.stringify(vi.mocked(showToast).mock.calls)).toContain('still connected'));
});
it('evicts both list and details on disconnect', async () => {
  vi.spyOn(api, 'orcaCloudLogout').mockResolvedValue({ success: true });
  await connected();
  click('PLA');
  await wait(() => expect(target.textContent).toContain('private-value'));
  find('[role=dialog] button').click();
  vi.mocked(api.orcaCloudStatus).mockResolvedValue({ connected: false } as any);
  click('orcaCloud.logout');
  await wait(() => expect(button('orcaCloud.logout')).toBeUndefined());
  expect(JSON.stringify(queryClient.getQueriesData({}))).not.toContain('private-value');
});
it('focuses and names the detail close button', () => {
  vi.spyOn(api, 'orcaCloudGetProfile').mockResolvedValue({ setting: {} } as any);
  show(Detail, { setting, scope, t, onClose: vi.fn() });
  expect(document.activeElement).toBe(find('[role=dialog] button'));
  expect(document.activeElement?.getAttribute('aria-label')).toBe('common.close');
});

function savedModel() {
  return { jobId: 1, jobState: { status: 'completed', request_snapshot: {},
    provenance: { state: 'resolved', printer_revision_id: 7, process_revision_id: 8, filament_revision_ids: [9] } },
    enqueue: vi.fn().mockRejectedValue(new ApiError('warning', 409, 'slicer_acknowledgement_required')) };
}
const prepared = { request: {}, revision_ids: { printer: 7, process: 8, filaments: [9] } } as any;
function approve() {
  const buttons = target.querySelectorAll<HTMLButtonElement>('[role=dialog] button');
  buttons[buttons.length - 1].click();
  flushSync();
}
async function promptTitle(fragment: string) {
  await wait(() => expect(find('[role=dialog] h3')?.textContent).toMatch(new RegExp(fragment, 'i')));
}
it('drops pending preparation after changing jobs', async () => {
  const model = $state(savedModel());
  const pending = Promise.withResolvers<any>();
  vi.spyOn(api, 'prepareResliceRequest').mockReturnValue(pending.promise);
  show(History, { model });
  click('xact');
  model.jobId++;
  flushSync();
  pending.resolve(prepared);
  await tick();
  expect(find('[role=dialog]')).toBeNull();
});
it('keeps one prompt and retains both acknowledgements', async () => {
  const prepare = vi.spyOn(api, 'prepareResliceRequest').mockResolvedValueOnce(prepared)
    .mockResolvedValueOnce({ ...prepared, tombstoned: true }).mockResolvedValue(prepared);
  show(History, { model: savedModel() });
  click('xact');
  await promptTitle('exact');
  approve();
  await promptTitle('safety|nozzle');
  approve();
  await promptTitle('tombstone');
  expect(target.querySelectorAll('[role=dialog]')).toHaveLength(1);
  approve();
  expect(prepare.mock.calls.at(-1)?.[1]).toMatchObject({ catalog_acknowledgement: { confirmed: true }, catalog_tombstone_acknowledgement: { confirmed: true } });
});
it('drops cancelled tombstone consent before upgrade', async () => {
  const prepare = vi.spyOn(api, 'prepareResliceRequest').mockResolvedValueOnce({ ...prepared, tombstoned: true }).mockResolvedValue(prepared);
  show(History, { model: savedModel() });
  click('xact');
  await promptTitle('tombstone');
  approve();
  await promptTitle('exact');
  approve();
  await promptTitle('safety|nozzle');
  click('common.cancel');
  click('pgrade');
  await promptTitle('upgrade');
  approve();
  await promptTitle('safety|nozzle');
  approve();
  expect(prepare.mock.calls.at(-1)?.[1]).toEqual({ mode: 'upgrade', catalog_acknowledgement: { confirmed: true } });
});
it('uses the original revision for a deferred fetch', async () => {
  const model = $state(savedModel());
  const revision = vi.spyOn(api, 'getSlicerCatalogRevision').mockResolvedValue({} as any);
  show(Saved, { model });
  const old = queryClient.getQueryCache().find({ queryKey: ['slicerCatalogRevision', 7] })!;
  model.jobState.provenance.printer_revision_id = 10;
  flushSync();
  await wait(() => expect(queryClient.isFetching()).toBe(0));
  await old.fetch();
  expect(revision.mock.calls.at(-1)?.[0]).toBe(7);
});
it('warns when the saved plate cannot be drawn', async () => {
  vi.spyOn(api, 'getSlicerCatalogRevision').mockResolvedValue({ content: { printable_area: ['0x0','100x0','50x100'], printable_height: 100 } } as any);
  show(Saved, { model: savedModel() });
  await wait(() => expect(target.textContent).toContain('slicerReview.nonRectangular'));
});
it('translates saved results, estimates, destinations and historical actions', () => {
  vi.spyOn(api, 'getSlicerCatalogRevision').mockResolvedValue({} as any);
  show(Saved, { model: { ...savedModel(), result: { library_file_id: 1, name: 'Example' } } });
  for (const key of ['saved', 'time', 'savedLibrary', 'exact']) expect.soft(target.textContent).toContain('slicerReview.' + key);
});

function sidebar(locked: boolean, selectedObjectId?: number) {
  const settings = ['boolean','select'].map(kind => ({ kind, key: kind, label: kind, scope: 'object', mode: 'simple', value: 'false', choices: [{ value: 'a', label: 'A' }] }));
  show(Sidebar, { scope: 'object', supportsObjectState: true, objects: [{ id: 1, name: 'Test', locked }], selectedObjectId,
    settings, mode: 'simple', pageId: 'p', pages: [{ id: 'p', label: 'Page one', groups: [{ options: ['boolean','select'] }] }, { id: 'q', label: 'Page two', groups: [] }] });
}
it('offers process pages while editing objects', () => {
  sidebar(false, 1);
  expect(button('Page two')).toBeTruthy();
});
it.each([true, false])('blocks ignored edits for locked or missing object (%s)', locked => {
  sidebar(locked, locked ? 1 : undefined);
  expect(find('input[type=checkbox]').matches(':disabled')).toBe(true);
});
it('renders schema choices for object overrides', () => {
  sidebar(false, 1);
  expect(find('label select option[value=a]')).toBeTruthy();
});
it('keeps the previous visibility after failed persistence', () => {
  vi.stubGlobal('localStorage', { getItem: () => JSON.stringify([{ id: '1', name: 'A', description: '', type: 'filament', settings: {}, showInModal: true }]), setItem: () => { throw new Error('quota'); } });
  show(Templates, { t });
  find('[title$=shownInModals]').click();
  flushSync();
  expect(find('[title$=shownInModals]')).toBeTruthy();
  expect(showToast).toHaveBeenCalledWith('slicerReview.storageError', 'error');
});
it.each([true, false])('shows confirmed sharing after failure or cancellation (shared=%s)', async shared => {
  vi.spyOn(api, 'listSlicerCatalogAccounts').mockResolvedValue([{ id: 1, source: 'cloud', sharing_state: shared ? 'shared' : 'private' }] as any);
  vi.spyOn(api, 'listSlicerCatalogProfiles').mockResolvedValue([]);
  vi.spyOn(api, 'listSlicerCompatibilityMappings').mockResolvedValue([]);
  vi.spyOn(api, 'listSlicerCatalogReviews').mockResolvedValue([]);
  vi.spyOn(api, 'getPrinters').mockResolvedValue([]);
  vi.spyOn(api, 'setSlicerCatalogSharing').mockRejectedValue(new Error('failed to unshare'));
  show(Catalog);
  await wait(() => expect(find('input[type=checkbox]')).toBeTruthy());
  const input = find('input[type=checkbox]');
  input.click();
  flushSync();
  if (!shared) click('Cancel');
  expect(input.checked).toBe(shared);
  if (shared) await wait(() => expect(target.textContent).toContain('failed to unshare'));
});

function selectSession(id: number) {
  (url as ReturnType<typeof writable<URL>>).set(new URL('http://localhost/?calibrationSession=' + id));
  flushSync();
}
function checkbox(label: string) {
  return [...target.querySelectorAll('label')].find(l => l.textContent?.includes(label))!.querySelector('input')!;
}
async function calibration(status?: string) {
  const session = (id: number) => ({ id, printer_id: id, nozzle_diameter: 0.4, results: {}, setting_limits: {}, prints: status ? { temperature: 33 } : {}, runs: { temperature: 4 },
    parameters: { temperature: { lowest: 190, highest: 220, baseline: 200, increment: 5 } } });
  vi.spyOn(api, 'listCalibrationSessions').mockResolvedValue([session(1), session(2)] as any);
  vi.spyOn(api, 'getCalibrationSession').mockImplementation(async id => session(id) as any);
  vi.spyOn(api, 'getPrinterStatus').mockResolvedValue({ ams: [{ id: 0, tray: [{ id: 0, tray_type: 'PLA' }] }] } as any);
  vi.spyOn(api, 'listSlicerCatalogProfiles').mockResolvedValue([]);
  vi.spyOn(api, 'listSlicerCatalogBindings').mockResolvedValue([]);
  vi.spyOn(api, 'getSlicerCatalogRevision').mockResolvedValue({} as any);
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue({} as any);
  vi.spyOn(api, 'getSpools').mockResolvedValue([]);
  vi.spyOn(api, 'listCalibrationEvidence').mockResolvedValue([]);
  vi.spyOn(api, 'getSliceJob').mockResolvedValue({ status: 'completed', calibration_contract: '3' } as any);
  const queue = vi.spyOn(api, 'getQueueItem').mockResolvedValue({ id: 33, status } as any);
  if (status === 'failure') queue.mockRejectedValueOnce(new Error('queue unavailable'));
  selectSession(1);
  show(Guided, { printers });
  await wait(() => expect(button('Delete session')).toBeTruthy());
  await wait(() => expect(queryClient.isFetching()).toBe(0));
  return queue;
}
it.each(['starting', 'queued', 'failure'])('locks calibration while queue state is %s', async status => {
  const queue = await calibration(status);
  expect(button('Delete session').disabled).toBe(true);
  queue.mockResolvedValue({ id: 33, status: 'completed' } as any);
  if (status === 'failure') click('retry');
  await vi.waitFor(() => expect(button('Delete session').disabled).toBe(false), { timeout: 1800 });
});
it('attaches a pending camera capture to its original test', async () => {
  const capture = Promise.withResolvers<Blob>();
  vi.spyOn(api, 'captureCalibrationPhoto').mockReturnValue(capture.promise);
  const upload = vi.spyOn(api, 'uploadCalibrationEvidence').mockResolvedValue({} as any);
  await calibration();
  click('Capture photo');
  await tick();
  selectSession(2);
  await wait(() => expect(queryClient.getQueryData(['calibrationSession', 2])).toBeTruthy());
  capture.resolve(new Blob());
  await wait(() => expect(upload.mock.calls[0]?.slice(0, 2)).toEqual([1, 'temperature']));
});
it('requires an explicit selection even with AMS slot zero loaded', async () => {
  await calibration();
  checkbox('Use AMS').click();
  checkbox('Plate clear').click();
  flushSync();
  expect(button('Print test').disabled).toBe(true);
  change(find('option[value="0"]').parentElement as HTMLInputElement, '0');
  expect(button('Print test').disabled).toBe(false);
});
it('resets sharing and AMS on session switch', async () => {
  await calibration();
  checkbox('Use AMS').click();
  checkbox('Share with everyone').click();
  flushSync();
  selectSession(2);
  await wait(() => expect(queryClient.getQueryData(['calibrationSession', 2])).toBeTruthy());
  await wait(() => expect(checkbox('Use AMS').checked).toBe(false));
  expect(checkbox('Share with everyone').checked).toBe(false);
});
