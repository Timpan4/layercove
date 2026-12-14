import { test, expect } from './test';
import type { Page } from '@playwright/test';
import type { PrintQueueItemCreate, SliceRequest } from '../src/api/client';

test.use({ serviceWorkers: 'block' });

const file = {
  id: 8, filename: 'enclosure.gcode.3mf', file_type: '3mf', file_size: 1024, folder_id: null,
  thumbnail_path: null, print_count: 0, duplicate_count: 0, created_at: '2026-10-02T07:00:00Z', tags: [],
  metadata: { destination_artifact_kind: 'bambu_3mf' },
};
const printers = [
  { id: 1, name: 'Birch', location: 'Lab' }, { id: 2, name: 'Oak', location: 'Office' },
].map(p => ({ ...p, model: 'X1C', provider: 'bambu', is_active: true, capabilities: { ams: true } }));
const filament = { slot_id: 1, type: 'PLA', color: '#CC0000', used_grams: 60, used_meters: 18 };
const profiles = ['printer', 'process', 'filament'].map((profile_type, i) => ({
  profile_type, profile_id: i + 1, revision_id: i + 11, display_name: ['X1C', 'Standard', 'Generic PLA'][i],
  source: 'standard', remote_profile_id: `profile-${i}`, compatibility_metadata: i === 2 ? { filament_type: 'PLA' } : {},
}));

async function install(page: Page, options: { multiPlate?: boolean; deficit?: boolean; editing?: boolean } = {}) {
  const queued: PrintQueueItemCreate[] = [];
  const updated: PrintQueueItemCreate[] = [];
  const slices: SliceRequest[] = [];
  const unexpected: string[] = [];
  const plates = (options.multiPlate ? [1, 2] : [1]).map(index => ({
    index, name: `Part ${index}`, objects: ['Box'], filaments: [filament], has_thumbnail: false,
  }));
  let polls = 0;
  await page.routeWebSocket(/\/api\/v1\/ws/, () => {});
  await page.route(url => url.pathname.startsWith('/api/'), async route => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace(/^\/api\/v1/, '').replace(/\/$/, '');
    if (request.method() !== 'GET') {
      if (path === '/auth/ws-token' || path.endsWith('/camera/stream-token')) return route.fulfill({ json: { token: 'test-token' } });
      if (path === '/queue/material-check') {
        const body: PrintQueueItemCreate = request.postDataJSON();
        const confirm = body.use_ams === false || body.ams_mapping?.[0] === 1;
        return route.fulfill({ json: {
          external_spool: body.use_ams === false, supports_ams: true, material_unknown: confirm,
          filaments: [filament], blocking: [], advisories: confirm ? ['Please confirm this slot.'] : [],
          confirmation_key: confirm ? `confirm-${body.printer_id}-${body.plate_id}` : null,
        } });
      }
      if (path === '/queue/batches') return route.fulfill({ json: { id: 52 } });
      if (path === '/queue' && request.method() === 'POST') {
        queued.push(request.postDataJSON());
        return route.fulfill({ json: { id: queued.length } });
      }
      if (path === '/queue/13' && request.method() === 'PATCH') {
        updated.push(request.postDataJSON());
        return route.fulfill({ json: { id: 13 } });
      }
      if (path === '/library/files/9/slice') {
        slices.push(request.postDataJSON());
        return route.fulfill({ json: { job_id: 127 } });
      }
      unexpected.push(`${request.method()} ${path}`);
      return route.fulfill({ status: 405, json: { detail: 'Unexpected write' } });
    }
    let body: unknown = [];
    if (path === '/auth/status') body = { auth_enabled: false, requires_setup: false };
    if (path === '/settings') body = {
      check_updates: false, use_slicer_api: true, gcode_snippets: 'configured', currency: 'USD',
      date_format: 'iso', time_format: '24h', stagger_group_size: 1, stagger_interval_minutes: 7,
    };
    if (path === '/printers') body = [...printers, { ...printers[0], id: 3, name: 'Other provider', provider: 'moonraker' }];
    if (path === '/printers/available-filaments') body = [{ type: 'PLA', color: '#0000FF', tray_sub_brands: 'PLA Silk' }];
    if (/^\/printers\/\d+\/status$/.test(path)) {
      const first = path.includes('/1/');
      const colors = first ? ['CC0000FF', '0000FFFF'] : ['0000FFFF', 'CC0000FF'];
      body = {
        connected: true, state: first ? 'IDLE' : 'RUNNING', vt_tray: [],
        ams: [{ id: 0, tray: colors.map((tray_color, id) => ({ id, tray_type: 'PLA', tray_color })) }],
      };
    }
    if (path.endsWith('/inventory-remain')) body = { inventory_remain_g: {} };
    if (path === '/inventory/assignments' && options.deficit) body = [{
      printer_id: 1, ams_id: 0, tray_id: 0, spool: { label_weight: 500, weight_used: 490, cost_per_kg: 15 },
    }];
    if (path === '/library/files') body = [file, { ...file, id: 9, filename: 'shell.stl', file_type: 'stl' }];
    if (path === '/library/files/8') body = file;
    if (path === '/library/stats') body = { total_files: 2, total_folders: 0, total_size_bytes: 2048 };
    if (path === '/library/trash') body = { total: 0, items: [] };
    if (path.endsWith('/plates')) body = { is_multi_plate: options.multiPlate ?? false, plates };
    if (path.endsWith('/filament-requirements')) body = { filaments: path.includes('/9/') ? [] : [filament] };
    if (path === '/queue' && options.editing) body = [{
      id: 13, library_file_id: file.id, library_file_name: file.filename, printer_id: 1, printer_name: 'Birch',
      plate_id: 1, use_ams: false, nozzle_mapping: [1], manual_start: true, scheduled_time: null,
      status: 'pending', position: 1, created_at: file.created_at, timelapse: true,
      filament_overrides: [{ slot_id: 1, type: 'PLA', color: '#CC0000', force_color_match: true }],
    }];
    if (path === '/slicer/catalog/profiles') body = profiles;
    if (path === '/slicer/catalog/bindings') body = [{
      id: 5, profile_id: 1, printer_id: 1, printer_name: 'Birch', profile_name: 'X1C', expected_nozzle_diameter: 0.4,
      tool_index: 0, default_process_profile_id: 2, is_active: true, confirmed_at: '2026-10-02T07:00:00Z',
      readiness: { state: 'ready', reason_codes: [] }, nozzle: { status: 'confirmed', diameter: 0.4, tool_index: 0 },
    }];
    if (path.endsWith('/classification')) body = {
      selected_printer: profiles.slice(1).map(profile => ({ ...profile, classification: {
        group: 'selected_printer', selectable: true, auto_selectable: true, readiness: 'ready',
        reason_codes: [], reason_details: [], acknowledgement_required: false,
      } })), other_installed_printers: [], unclassified: [], incompatible: [],
    };
    if (path.endsWith('/bindings/5/preferences')) body = [{ key: 'filament_profile', value: { profile_id: 3 } }];
    if (path === '/slice-jobs/127') {
      body = ++polls === 1
        ? { status: 'running', progress: { stage: 'Infill', total_percent: 67, multi_plate_count: 2, multi_plate_index: 1 } }
        : { status: 'failed', error_detail: 'Model is outside the printable area' };
    }
    return route.fulfill({ json: body });
  });
  return { queued, updated, slices, unexpected };
}

async function openPrint(page: Page) {
  await page.goto('/files');
  await page.getByRole('button', { name: 'Actions: enclosure.gcode.3mf', exact: true }).click();
  await page.getByRole('button', { name: 'Print', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: /Birch/ })).toBeVisible();
  return dialog;
}

test('a new Bambu job can use external TPU with a fresh material check and no AMS mapping', async ({ page }) => {
  const { queued, unexpected } = await install(page);
  const tpu = { ...filament, type: 'TPU' };
  await page.route('**/filament-requirements*', route => route.fulfill({ json: { filaments: [tpu] } }));
  await page.route('**/queue/material-check', route => {
    const external = route.request().postDataJSON().use_ams === false;
    return route.fulfill({ json: {
      external_spool: external, supports_ams: true, filaments: [tpu],
      blocking: external ? [] : ['AMS contains PLA'], advisories: [],
      confirmation_key: external ? 'external-tpu' : null,
    } });
  });
  const dialog = await openPrint(page);
  await dialog.getByRole('button', { name: /Birch/ }).click();
  await expect(dialog.getByText(/AMS contains PLA/)).toBeVisible();
  const external = dialog.getByRole('checkbox', { name: 'Use external spool' });
  await expect(external).toBeVisible();
  await external.check();
  const confirm = dialog.getByLabel(/checked the nozzle for Birch/);
  const submit = dialog.locator('button[type="submit"]');
  await expect(confirm).toBeVisible();
  await expect(submit).toBeDisabled();
  await confirm.check();
  await external.uncheck();
  await expect(dialog.getByText(/AMS contains PLA/)).toBeVisible();
  await external.check();
  await expect(confirm).not.toBeChecked();
  await confirm.check();
  await submit.click();
  await expect(dialog).toHaveCount(0);
  expect(queued).toMatchObject([{ printer_id: 1, use_ams: false, ams_mapping: null, material_confirmation: 'external-tpu' }]);
  expect(unexpected).toEqual([]);
});

test('multiple printers use their own AMS slots, confirmations and staggered schedule', async ({ page }) => {
  const { queued, unexpected } = await install(page);
  const dialog = await openPrint(page);
  await expect(dialog.getByText('Other provider')).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Select all', exact: true }).click();
  await expect(dialog.getByText('2 printers selected')).toBeVisible();
  await dialog.getByRole('button', { name: 'Schedule', exact: true }).click();
  await dialog.getByLabel('Stagger printer starts').check();
  await expect(dialog.getByLabel('Group size')).toHaveValue('1');
  const submit = dialog.locator('button[type="submit"]');
  const confirmation = dialog.getByLabel(/checked the nozzle for Oak/);
  await expect(confirmation).toBeVisible();
  await expect(submit).toBeDisabled();
  await confirmation.check();
  await submit.click();
  await expect(dialog).toHaveCount(0);
  expect(queued).toHaveLength(2);
  expect(queued[0]).toMatchObject({ printer_id: 1, plate_id: 1, ams_mapping: [0] });
  expect(queued[1]).toMatchObject({ printer_id: 2, plate_id: 1, ams_mapping: [1], material_confirmation: 'confirm-2-1' });
  expect(Date.parse(queued[1].scheduled_time ?? '') - Date.parse(queued[0].scheduled_time ?? '')).toBe(420_000);
  expect(unexpected).toEqual([]);
});

test('a failed check blocks submission until retry, and changing one custom mapping preserves the other', async ({ page }) => {
  const { queued, unexpected } = await install(page);
  const dialog = await openPrint(page);
  await page.route('**/queue/material-check', route => route.fulfill({
    status: 503, json: { detail: 'Unable to verify the slot' },
  }), { times: 1 });
  await dialog.getByRole('button', { name: 'Select all', exact: true }).click();
  const submit = dialog.locator('button[type="submit"]');
  await expect(dialog.getByText('Could not check filament and nozzle', { exact: false })).toBeVisible();
  await expect(submit).toBeDisabled();
  await dialog.getByRole('button', { name: 'Retry check' }).click();
  await expect(dialog.getByLabel(/checked the nozzle for Oak/)).toBeVisible();
  await dialog.getByLabel('Custom mapping').last().check();
  await dialog.getByRole('combobox', { name: 'PLA · 1' }).selectOption('0');
  await expect(submit).toBeEnabled();
  await submit.click();
  await expect(dialog).toHaveCount(0);
  expect(queued.map(item => [item.printer_id, item.ams_mapping])).toEqual([[1, [0]], [2, [0]]]);
  expect(unexpected).toEqual([]);
});

test('manual mappings replace obsolete checks and an explicit weight override reaches the queue', async ({ page }) => {
  const { queued, unexpected } = await install(page, { deficit: true });
  const dialog = await openPrint(page);
  await dialog.getByRole('button', { name: /Birch/ }).click();
  await dialog.getByRole('button', { name: /Filament Mapping/ }).click();
  const slot = dialog.getByRole('combobox', { name: 'PLA · 1' });
  await slot.selectOption('1');
  await dialog.getByLabel(/checked the nozzle for Birch/).check();
  await slot.selectOption('0');
  await expect(dialog.getByLabel(/checked the nozzle for Birch/)).toHaveCount(0);
  await dialog.getByLabel('Force color match').check();
  await dialog.getByLabel('Inject auto-print G-code').check();
  await dialog.locator('button[type="submit"]').click();
  await expect(page.getByRole('heading', { name: 'Not enough filament' })).toBeVisible();
  expect(queued).toEqual([]);
  await page.getByRole('button', { name: 'Print anyway' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(queued).toHaveLength(1);
  expect(queued[0]).toMatchObject({ library_file_id: 8, printer_id: 1, ams_mapping: [0], insert_at_top: true,
    insert_position: 1, skip_filament_check: true, gcode_injection: true,
    filament_overrides: [{ slot_id: 1, force_color_match: true }] });
  expect(queued[0]).not.toHaveProperty('material_confirmation');
  expect(unexpected).toEqual([]);
});

test('ASAP batches retain plate order and advance the queue position by copy count', async ({ page }) => {
  const { queued, unexpected } = await install(page, { multiPlate: true });
  const dialog = await openPrint(page);
  await dialog.getByRole('button', { name: 'Select All 2 Plates' }).click();
  await dialog.getByRole('button', { name: /Birch/ }).click();
  await dialog.getByLabel('Quantity').fill('3');
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toHaveCount(0);
  expect(queued).toHaveLength(2);
  expect(queued[0]).toMatchObject({ plate_id: 1, insert_position: 1, quantity: 3, batch_id: 52 });
  expect(queued[1]).toMatchObject({ plate_id: 2, insert_position: 4, quantity: 3, batch_id: 52 });
  expect(unexpected).toEqual([]);
});

test('a queued model assignment carries location, substitution and manual start', async ({ page }) => {
  const { queued, unexpected } = await install(page);
  const dialog = await openPrint(page);
  await dialog.getByRole('button', { name: 'Any Model' }).click();
  await dialog.getByLabel(/Location Filter/).selectOption('Lab');
  await dialog.getByRole('combobox', { name: 'PLA · 1' }).selectOption('PLA|#0000FF');
  await dialog.getByRole('button', { name: 'Queue', exact: true }).click();
  await dialog.getByLabel('Require manual start').check();
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toHaveCount(0);
  expect(queued).toHaveLength(1);
  expect(queued[0]).toMatchObject({ printer_id: null, target_model: 'X1C', target_location: 'Lab',
    manual_start: true, filament_overrides: [{ slot_id: 1, type: 'PLA', color: '#0000FF' }] });
  expect(queued[0]).not.toHaveProperty('insert_at_top');
  expect(unexpected).toEqual([]);
});

test('queue edits preserve external spool, nozzle and force-color choices', async ({ page }) => {
  const { queued, updated, unexpected } = await install(page, { editing: true });
  await page.goto('/queue');
  await page.getByTitle('Edit', { exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit Queue Item' });
  await dialog.getByLabel(/checked the nozzle for Birch/).check();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  expect(queued).toEqual([]);
  expect(updated).toHaveLength(1);
  expect(updated[0]).toMatchObject({ use_ams: false, ams_mapping: null, nozzle_mapping: [1], manual_start: true,
    timelapse: true, material_confirmation: 'confirm-1-1', filament_overrides: [{ slot_id: 1, force_color_match: true }] });
  expect(unexpected).toEqual([]);
});

async function openSlice(page: Page) {
  await page.goto('/files');
  await page.getByRole('button', { name: 'Actions: shell.stl' }).click();
  await page.getByRole('button', { name: 'Quick slice', exact: true }).press('Enter');
  await page.getByRole('combobox', { name: 'Physical printer' }).selectOption('1');
}

test('Escape closes just the filament editor and returns to the current slice', async ({ page }) => {
  const { unexpected } = await install(page);
  await page.route('**/slicer/catalog/revisions/13', route => route.fulfill({ json: { id: 13, content: {} } }));
  await openSlice(page);
  await page.getByRole('button', { name: 'Edit filament 1 settings' }).click();
  await expect(page.getByRole('dialog', { name: 'Edit filament profile' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Edit filament profile' })).toHaveCount(0);
  await expect(page.getByRole('combobox', { name: 'Physical printer' })).toHaveValue('1');
  expect(unexpected).toEqual([]);
});

test('changing a filament profile clears consent and a saved copy preserves the other tool', async ({ page }) => {
  const { unexpected } = await install(page);
  const copied = { ...profiles[2], profile_id: 7, revision_id: 17, display_name: 'Low temperature PLA', source: 'local' };
  await page.route('**/slicer/catalog/revisions/13', route => route.fulfill({
    json: { id: 13, content: { name: 'Original', nozzle_temperature: [220, 225], compatible_printers: ['X1C'] } },
  }));
  await openSlice(page);
  const confirm = page.getByLabel(/the file does not say which material it needs/);
  await confirm.check();
  await page.getByRole('button', { name: 'Edit filament 1 settings' }).click();
  const editor = page.getByRole('dialog', { name: 'Edit filament profile' });
  await editor.getByLabel('Copy name').fill(copied.display_name);
  await editor.getByLabel('Nozzle temperature (°C)', { exact: true }).fill('210');
  await page.route('**/slicer/catalog/profiles/3/filament-copy', route => route.fulfill({ json: copied }));
  await page.route('**/slicer/catalog/profiles', route => route.fulfill({ json: [...profiles, copied] }));
  await page.route('**/slicer/catalog/printers/1/classification*', route => route.fulfill({ json: {
    selected_printer: [...profiles.slice(1), copied].map(profile => ({ ...profile, classification: {
      group: 'selected_printer', selectable: true, auto_selectable: true, readiness: 'ready',
      reason_codes: [], reason_details: [], acknowledgement_required: false,
    } })), other_installed_printers: [], unclassified: [], incompatible: [],
  } }));
  await page.route('**/slicer/catalog/preferences', route => route.fulfill({ json: {} }));
  const copy = page.waitForRequest('**/slicer/catalog/profiles/3/filament-copy');
  await editor.getByRole('button', { name: 'Save and use local copy' }).click();
  expect((await copy).postDataJSON()).toEqual({
    name: copied.display_name, base_revision_id: 13, overrides: { nozzle_temperature: [210, 225] }, share_local_copy: false,
  });
  await expect(editor).toHaveCount(0);
  await expect(page.getByText('Selected: Low temperature PLA', { exact: true })).toBeVisible();
  await expect(confirm).not.toBeChecked();
  await expect(page.getByRole('button', { name: 'Slice', exact: true })).toBeDisabled();
  expect(unexpected).toEqual([]);
});

test('a completed slice refreshes the library and keeps the embedded profile warning visible', async ({ page }) => {
  const { slices, unexpected } = await install(page);
  await openSlice(page);
  await page.getByLabel(/the file does not say which material it needs/).check();
  await page.route('**/slice-jobs/127', route => route.fulfill({
    json: { status: 'completed', result: { embedded_settings_mismatch: true } },
  }));
  await page.route(url => url.pathname.endsWith('/library/files'), route => route.fulfill({
    json: [file, { ...file, id: 10, filename: 'shell.gcode.3mf' }],
  }));
  await page.getByRole('button', { name: 'Slice', exact: true }).click();
  const warning = page.getByRole('dialog', { name: 'Embedded settings used' });
  await expect(warning).toBeVisible();
  await expect(warning).toContainText('Review it before printing.');
  await warning.getByRole('button', { name: 'Close' }).click();
  await expect(page.getByRole('button', { name: 'Actions: shell.gcode.3mf' })).toBeVisible();
  expect(slices).toHaveLength(1);
  expect(unexpected).toEqual([]);
});

test('Quick slice sends acknowledged catalog evidence and keeps tracking after closing', async ({ page }) => {
  const { slices, unexpected } = await install(page);
  await openSlice(page);
  const submit = page.getByRole('button', { name: 'Slice', exact: true });
  const confirm = page.getByLabel(/the file does not say which material it needs/);
  await expect(confirm).toBeVisible();
  await expect(submit).toBeDisabled();
  await confirm.check();
  await submit.click();
  await expect(page.getByText(/Plate 1 of 2.*Infill.*67%/)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Slicing failed' })).toBeVisible();
  await expect(page.getByText('Model is outside the printable area')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: 'Close' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(slices).toHaveLength(1);
  expect(slices[0]).toMatchObject({
    destination_artifact_kind: 'bambu_3mf', catalog_binding_id: 5, catalog_process_profile_id: 2,
    catalog_filament_profile_ids: [3], catalog_acknowledgement: { confirmed: true, reason_codes: ['material_unverified'] },
    catalog_selection_evidence: { filaments: [{ slot_id: 1, profile_id: 3, revision_id: 13 }] },
  });
  expect(unexpected).toEqual([]);
});
