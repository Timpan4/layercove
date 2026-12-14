import JSZip from 'jszip';
import { createHash } from 'node:crypto';
import { test, expect } from './test';

test.use({ serviceWorkers: 'block' });

const firstLayer = 'G90\nM82\nG1 Z0.28\nG1 X10 Y10 E0\nG1 X20 Y10 E1\nG1 X20 Y20 E2\n';
const snapshot = {
  printer_preset: { source: 'local', id: 'Voron 300 0.4' },
  process_preset: { source: 'local', id: 'PLA 0.28' },
  filament_preset: { source: 'local', id: 'PLA' },
  destination_artifact_kind: 'klipper_gcode',
  plate: 2,
  schema_hash: 'a'.repeat(64),
  bed_type: 'Textured PEI Plate',
  process_overrides: { layer_height: 0.28 },
  model_state: {
    objects: [{ id: 'cube', transform: { position: [10, 20, 0], rotation: [0, 0, 0], scale: [1, 1, 1] }, overrides: { wall_loops: 3 } }],
    hidden_object_ids: [], lay_flat_object_ids: [], arrange: false,
  },
};
const sort = (value: unknown): unknown => Array.isArray(value) ? value.map(sort)
  : value && typeof value === 'object' ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => a.localeCompare(b)).map(([k, v]) => [k, sort(v)])) : value;
const longFilamentName = 'PLA preset for Voron with a long manufacturer and detailed print-quality description';
const longCompatibilityReason = 'compatibility unknown, nozzle match, ManufacturerSpecificCompatibilityDetailWithoutSpaces';
async function installFixture(page: import('@playwright/test').Page, options: { mismatch?: boolean; corrupt?: boolean; plate?: 'default' | 'all'; archive?: boolean; downloadError?: boolean; pending?: boolean; fresh?: boolean; longFilament?: boolean; processSettings?: boolean; profileSearch?: boolean } = {}) {
  const { plate: _plate, ...withoutPlate } = snapshot;
  const savedRequest = options.plate === 'default' ? withoutPlate : options.plate === 'all' ? { ...snapshot, plate: 0 } : snapshot;
  let sliceRequests = 0;
  let sliceRequest: unknown;
  let resliceComplete = false;
  let initialComplete = !options.pending;
  const libraryFile = (id: number, filename: string) => ({ id, filename, file_type: filename.endsWith('.gcode') ? 'gcode' : 'stl', file_size: 1024, folder_id: null, thumbnail_path: null, print_name: null, print_count: 0, duplicate_count: 0, created_at: '2026-10-01T00:00:00Z', tags: [] });
  const profile = (id: number, profile_type: string) => ({ profile_id: id, revision_id: 10 + id, source: 'orca_cloud', remote_profile_id: `profile-${id}`, profile_type, display_name: options.profileSearch && profile_type === 'process' ? '0.20mm Standard @Voron' : options.profileSearch && profile_type === 'filament' ? 'Inslogic 95A TPU' : `Cloud ${profile_type}`, content_hash: 'content', sharing_state: 'shared', tombstoned: false, stale: false, compatibility_metadata: {} });
  const unclassified = options.longFilament ? [{ ...profile(4, 'filament'), display_name: longFilamentName,
    classification: { group: 'unclassified', compatibility: 'unknown', readiness: 'acknowledgement_required', reason_codes: ['compatibility_unknown'], reason_details: [longCompatibilityReason], selectable: true, auto_selectable: false, acknowledgement_required: true } }] : options.profileSearch ? ['Generic ABS template', 'Generic PLA', 'İPLA template'].map((display_name, index) => ({ ...profile(index + 4, 'filament'), display_name,
      classification: { group: 'unclassified', compatibility: 'unknown', readiness: 'acknowledgement_required', reason_codes: ['compatibility_unknown'], reason_details: ['compatibility unknown'], selectable: true, auto_selectable: false, acknowledgement_required: true } })) : [];
  const binding = { id: 5, profile_id: 1, printer_id: 1, printer_name: 'Physical device', profile_name: 'Cloud machine', expected_nozzle_diameter: 0.4, tool_index: 0, default_process_profile_id: 2, default_filament_profile_id: 3, enforcement_state: 'shadow', is_active: true, confirmed_at: null, readiness: { state: 'ready', reason_codes: [] }, nozzle: { status: 'confirmed', diameter: 0.4, tool_index: 0 } };
  const contract = {
    contract_version: '1', engine: { name: 'OrcaSlicer', version: '2.4.2', commit: 'pinned' },
    image_identity: { digest: `sha256:${'b'.repeat(64)}` }, schema_hash: 'a'.repeat(64),
    capabilities: { process_schema: true, model_state: true, progress: true, cancel: false }, supported_scopes: ['global', 'object'],
    pages: options.processSettings ? [{ name: 'Quality', groups: [{ name: 'Layer height', options: ['layer_height'] }] }] : [],
    options: options.processSettings ? [{ key: 'layer_height', label: 'Layer height', units: 'mm', type: 'float', default: 0.2, mode: 'simple', min: 0.01, max: 1 }] : [],
    scopes: options.processSettings ? { layer_height: ['global', 'object'] } : {}, samples: options.processSettings ? { layer_height: 0.18 } : {},
  };
  const job = {
    job_id: 25, status: 'completed', kind: options.archive ? 'archive' : 'library_file', source_id: options.mismatch ? 99 : 42, source_name: 'cube.3mf',
    schema_hash: contract.schema_hash, request_snapshot: options.corrupt ? null : savedRequest, request_fingerprint: createHash('sha256').update(JSON.stringify(sort(savedRequest))).digest('hex'),
    created_at: '2026-10-01T00:00:00Z', started_at: null, completed_at: '2026-10-01T00:01:00Z', progress: null,
    provenance: { state: 'resolved', printer_revision_id: 11, process_revision_id: 12, filament_revision_ids: [13], selection_evidence: {}, created_at: '2026-10-01T00:00:00Z' },
    result: { ...(options.archive ? { archive_id: 77 } : { library_file_id: 77 }), name: 'edited-cube.gcode', print_time_seconds: 60, filament_used_g: 1 },
  };
  await page.route((url) => url.pathname.startsWith('/api/'), async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
    if (path.endsWith('/77/download')) {
      await route.fulfill(options.downloadError
        ? { status: 403, json: { detail: 'You cannot download this slice.' } }
        : { contentType: 'application/octet-stream', headers: { 'Content-Disposition': 'attachment; filename="edited-cube.gcode"' }, body: 'G90\n; exact edited job 25\nG1 X10 Y20 E3\n' });
      return;
    }
    if (route.request().method() === 'POST' && path.endsWith('/files/42/slice')) {
      sliceRequests++;
      sliceRequest = route.request().postDataJSON();
      await route.fulfill({ status: 202, json: { job_id: 37, status: 'pending', status_url: '/api/v1/slice-jobs/37' } });
      return;
    }
    if (path.includes('/gcode')) {
      await route.fulfill({ contentType: 'text/plain', body: firstLayer });
      return;
    }
    // A freshly submitted slice is tied to the actual request. Historical
    // reslices intentionally keep the original snapshot and fingerprint.
    const submitted = options.fresh && sliceRequest && typeof sliceRequest === 'object'
      ? { request_snapshot: sliceRequest, request_fingerprint: createHash('sha256').update(JSON.stringify(sort(sliceRequest))).digest('hex') }
      : {};
    const body = path.endsWith('/auth/status') ? { auth_enabled: false, requires_setup: false }
      : path.endsWith('/slice-jobs/25') ? { ...job, status: initialComplete ? 'completed' : 'running', result: initialComplete ? job.result : undefined }
      : path.endsWith('/slice-jobs/37') ? { ...job, ...submitted, job_id: 37, status: resliceComplete ? 'completed' : 'running', result: resliceComplete ? job.result : undefined }
      : path.endsWith('/reslice-request') ? { source_kind: 'library_file', source_id: 42, request: savedRequest, tombstoned: false, revision_ids: { printer: 11, process: 12, filaments: [13] } }
      : path.includes('/slicer/') && /capabilities|schema/.test(path) ? contract
      : path.endsWith('/slicer/catalog/profiles') ? [profile(1, 'printer'), profile(2, 'process'), profile(3, 'filament'), ...unclassified]
      : path.endsWith('/slicer/catalog/bindings') ? [binding]
      : path.endsWith('/classification') ? { selected_printer: ['process', 'filament'].map((type, index) => ({ ...profile(index + 2, type), classification: { group: 'selected_printer', compatibility: 'match', readiness: 'ready', reason_codes: [], reason_details: [], selectable: true, auto_selectable: true, acknowledgement_required: false } })), other_installed_printers: [], unclassified, incompatible: [] }
      : path.endsWith('/slicer/profiles/process') ? { preset_type: 'process', source: 'orca_cloud', id: 'profile-2', values: options.processSettings ? { layer_height: 0.2 } : {} }
      : path.endsWith('/printers') && options.fresh ? [{ id: 1, name: 'Physical device', provider: 'moonraker', is_active: true }]
      : path.endsWith('/library/files') ? [libraryFile(42, 'cube.stl'), ...(initialComplete ? [libraryFile(77, 'edited-cube.gcode')] : [])]
      : path.endsWith('/library/stats') ? { total_files: initialComplete ? 2 : 1, total_folders: 0, total_size_bytes: 2048 }
      : path.endsWith('/library/trash') ? { total: 0, items: [] }
      : /\/(files|archives)\/42\/plates$/.test(path) ? options.longFilament
        ? { file_id: 42, filename: 'cube.stl', is_multi_plate: false, plates: [] }
        : { file_id: 42, filename: 'cube.3mf', is_multi_plate: true, plates: [{ index: 1, objects: [], object_ids: [], filaments: [] }, { index: 2, objects: ['Cube'], object_ids: ['cube'], filaments: [] }] }
      : /\/(files|archives)\/42$/.test(path) ? { id: 42, filename: 'cube.3mf' }
      : path.endsWith('/files/77') ? { id: 77, filename: options.plate === 'all' ? 'cube.gcode.3mf' : 'cube.gcode' }
      : path.endsWith('/files/77/plates') ? { is_multi_plate: options.plate === 'all', plates: options.plate === 'all' ? [
        { index: 1, name: 'First plate', objects: [], filaments: [], has_thumbnail: false, thumbnail_url: null, print_time_seconds: 20, filament_used_grams: 0.3 },
        { index: 2, name: 'Second plate', objects: [], filaments: [], has_thumbnail: false, thumbnail_url: null, print_time_seconds: 40, filament_used_grams: 0.7 },
      ] : [] }
      : path.endsWith('/filament-requirements') ? { filaments: [] }
      : path.endsWith('/settings') ? { currency: 'USD', use_slicer_api: options.longFilament }
      : path.includes('/revisions/11') ? { id: 11, profile_id: 1, review_state: 'approved', content_hash: 'bed', content: { printable_area: ['0x0', '300x0', '300x300', '0x300'], printable_height: '300' } }
      : [];
    await route.fulfill({ json: body });
  });
  return { get sliceRequests() { return sliceRequests; }, get sliceRequest() { return sliceRequest; }, completeReslice() { resliceComplete = true; }, completeInitial() { initialComplete = true; } };
}

for (const width of [1280, 390]) {
  test(`catalog search explains matches and preserves active profiles at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const fixture = await installFixture(page, { fresh: true, profileSearch: true });
    await page.goto('/slicer/workbench?library_file=42');
    await page.getByRole('button', { name: 'Print setup', exact: true }).click();
    await page.getByRole('combobox', { name: 'Physical printer', exact: true }).selectOption('1');
    await page.getByRole('combobox', { name: 'Exact slicer binding', exact: true }).selectOption('5');
    await page.getByRole('group', { name: 'Filament profile', exact: true }).getByRole('radio', { name: /Inslogic 95A TPU/ }).check();
    // cube.stl states no material, so the backend gate needs an acknowledgement before Slice plate enables.
    await page.getByRole('checkbox', { name: /Slice anyway\?/ }).check();
    await page.getByRole('searchbox', { name: 'Search catalog profiles', exact: true }).fill('PLA');
    await expect(page.getByText('Selected: 0.20mm Standard @Voron', { exact: true })).toBeVisible();
    await expect(page.getByText('Selected: Inslogic 95A TPU', { exact: true })).toBeVisible();
    const filaments = page.getByRole('group', { name: 'Filament profile', exact: true });
    await expect(filaments.getByRole('group', { name: 'Unknown material (3)', exact: true })).toBeVisible();
    await expect(filaments.getByRole('radio', { name: /Generic ABS template/ })).toBeVisible();
    await expect(filaments.getByRole('radio', { name: /Generic PLA/ })).toBeVisible();
    await expect(filaments.locator('mark')).toHaveText(['pla', 'PLA', 'PLA']);
    await expect(page.getByRole('button', { name: 'Slice plate', exact: true })).toBeEnabled();
    await page.getByRole('searchbox', { name: 'Search catalog profiles', exact: true }).fill('İPLA');
    await expect(filaments.locator('mark')).toHaveText(['İPLA']);
    await page.getByRole('searchbox', { name: 'Search catalog profiles', exact: true }).fill('');
    await expect(filaments.locator('mark')).toHaveCount(0);
    await expect(filaments.getByRole('radio', { name: /Inslogic 95A TPU/ })).toBeChecked();
    expect(fixture.sliceRequests).toBe(0);
  });

  for (const scope of ['global', 'object'] as const) {
    test(`typed decimal process settings retain their value at ${width}px (${scope})`, async ({ page }) => {
      await page.setViewportSize({ width, height: 844 });
      const fixture = await installFixture(page, { fresh: true, processSettings: true });
      await page.route('**/api/v1/library/files/42/plates', (route) => route.fulfill({ json: {
        file_id: 42, filename: 'cube.3mf', is_multi_plate: false,
        plates: [{ index: 1, objects: ['Cube'], object_ids: ['cube'], filaments: [] }],
      } }));
      await page.goto('/slicer/workbench?library_file=42');
      await page.getByRole('button', { name: 'Print setup', exact: true }).click();
      await page.getByRole('combobox', { name: 'Physical printer', exact: true }).selectOption('1');
      await page.getByRole('combobox', { name: 'Exact slicer binding', exact: true }).selectOption('5');
      if (scope === 'object') await page.getByRole('button', { name: 'All settings', exact: true }).click();
      if (scope === 'object') await page.getByRole('button', { name: 'object', exact: true }).click();
      const height = page.getByRole('spinbutton', { name: 'Layer height', exact: true });
      await expect(height).toHaveValue('0.2');
      await height.press('ControlOrMeta+A');
      await height.pressSequentially('0.28');
      await expect(height).toHaveValue('0.28');
      await height.press('Tab');
      await expect(height).toHaveValue('0.28');
      await height.fill('');
      await expect(height).toHaveValue('');
      await height.press('Tab');
      await expect(height).toHaveValue('0.28');
      if (scope === 'global') {
        await page.getByRole('button', { name: 'Undo', exact: true }).click();
        await expect(height).toHaveValue('0.2');
        await page.getByRole('button', { name: 'Redo', exact: true }).click();
        await expect(height).toHaveValue('0.28');
      }
      if (scope === 'object') {
        await page.getByRole('button', { name: 'Done', exact: true }).click();
        await page.getByRole('button', { name: 'Print setup', exact: true }).click();
      }
      await page.getByRole('radio', { name: /Cloud filament/ }).check();
      await page.getByRole('checkbox', { name: /Slice anyway\?/ }).check();
      await page.getByRole('button', { name: 'Slice plate', exact: true }).click();
      expect(fixture.sliceRequests).toBe(1);
      expect(fixture.sliceRequest).toMatchObject(scope === 'global'
        ? { process_overrides: { layer_height: 0.28 } }
        : { model_state: { objects: [{ id: 'cube', overrides: { layer_height: 0.28 } }] } });
    });
  }

  test(`process edits can be undone, redone and replaced at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const fixture = await installFixture(page, { fresh: true, processSettings: true });
    await page.goto('/slicer/workbench?library_file=42');
    await page.getByRole('button', { name: 'Print setup', exact: true }).click();
    await page.getByRole('combobox', { name: 'Physical printer', exact: true }).selectOption('1');
    await page.getByRole('combobox', { name: 'Exact slicer binding', exact: true }).selectOption('5');
    const height = page.getByRole('spinbutton', { name: 'Layer height', exact: true });
    const undo = page.getByRole('button', { name: 'Undo', exact: true });
    const redo = page.getByRole('button', { name: 'Redo', exact: true });
    await expect(height).toHaveValue('0.2');
    await expect(undo).toBeDisabled();
    await expect(redo).toBeDisabled();
    await height.fill('0.2');
    await expect(undo).toBeDisabled();
    await height.fill('0.28');
    await height.fill('0.2');
    await expect(undo).toBeDisabled();
    await expect(redo).toBeDisabled();
    await height.fill('0.28');
    await expect(height).toHaveValue('0.28');
    await expect(undo).toBeEnabled();
    await expect(redo).toBeDisabled();
    await undo.click();
    await expect(height).toHaveValue('0.2');
    await expect(undo).toBeDisabled();
    await expect(redo).toBeEnabled();
    await redo.click();
    await expect(height).toHaveValue('0.28');
    await expect(undo).toBeEnabled();
    await expect(redo).toBeDisabled();
    await height.fill('0.2');
    await undo.click();
    await expect(height).toHaveValue('0.28');
    await redo.click();
    await expect(height).toHaveValue('0.2');
    await undo.click();
    await expect(height).toHaveValue('0.28');
    await height.press('Tab');
    await height.press('End');
    await height.press('Backspace');
    await height.pressSequentially('9');
    await height.press('Tab');
    await expect(height).toHaveValue('0.29');
    await undo.click();
    await expect(height).toHaveValue('0.28');
    await redo.click();
    await expect(height).toHaveValue('0.29');
    await undo.click();
    await undo.click();
    await expect(height).toHaveValue('0.2');
    await height.fill('0.24');
    await expect(redo).toBeDisabled();
    await undo.click();
    await expect(height).toHaveValue('0.2');
    await expect(undo).toBeDisabled();
    expect(fixture.sliceRequests).toBe(0);
  });

  test(`quick slicing keeps full filament names readable and compatibility reasons in the tooltip at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installFixture(page, { fresh: true, longFilament: true });
    await page.goto('/files');
    await page.getByRole('button', { name: 'List view', exact: true }).click();
    const fileRow = page.locator('[class~="grid"][class~="cursor-pointer"]').filter({ has: page.getByText('cube.stl', { exact: true }) });
    await fileRow.getByRole('button', { name: 'Quick slice', exact: true }).click();
    await page.getByRole('combobox', { name: 'Physical printer', exact: true }).selectOption('1');
    await page.getByRole('combobox', { name: 'Exact slicer binding', exact: true }).selectOption('5');
    const filamentGroup = page.getByRole('group', { name: 'Filament profile', exact: true });
    await expect(filamentGroup.getByRole('group', { name: 'Unknown material (2)', exact: true })).toBeVisible();
    const name = filamentGroup.getByText(longFilamentName, { exact: true });
    const row = filamentGroup.getByRole('radio', { name: new RegExp(longFilamentName) });
    await expect(row).toHaveAccessibleDescription(`Manual confirmation required · ${longCompatibilityReason}`);
    await expect(filamentGroup.getByTitle(`Manual confirmation required · ${longCompatibilityReason}`, { exact: true })).toBeVisible();
    for (const text of [name]) {
      await expect(text).toBeVisible();
      const fits = await text.evaluate((element) => {
        const range = document.createRange();
        range.selectNodeContents(element);
        const textBounds = range.getBoundingClientRect();
        const ownerBounds = element.closest('label')!.getBoundingClientRect();
        return textBounds.left >= ownerBounds.left && textBounds.right <= ownerBounds.right
          && ownerBounds.right <= window.innerWidth;
      });
      expect.soft(fits).toBe(true);
    }
    await name.click();
    const confirmation = page.getByRole('checkbox', { name: /Confirm.*before slicing/ });
    await expect(confirmation).not.toBeChecked();
    await expect(page.getByRole('button', { name: 'Slice', exact: true })).toBeDisabled();
    await confirmation.check();
    await expect(page.getByRole('button', { name: 'Slice', exact: true })).toBeEnabled();
  });

  test(`a fresh workbench result downloads the completed slice after settings change at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const fixture = await installFixture(page, { fresh: true });
    await page.route('**/queue/material-check', route => route.fulfill({ json: {
      external_spool: true, supports_ams: false, material_unknown: false,
      filaments: [], blocking: [], advisories: [], confirmation_key: null,
    } }));
    await page.route(/\/printers\/?$/, route => route.fulfill({ json: [
      { id: 1, name: 'Physical device', provider: 'moonraker', is_active: true },
      { id: 2, name: 'Other machine', provider: 'moonraker', is_active: true },
    ] }));
    await page.goto('/slicer/workbench?library_file=42');
    await page.getByRole('button', { name: 'Print setup', exact: true }).click();
    await page.getByRole('combobox', { name: 'Physical printer' }).selectOption('1');
    await page.getByRole('combobox', { name: 'Exact slicer binding' }).selectOption('5');
    await page.getByRole('radio', { name: /Cloud filament/ }).check();
    await page.getByRole('checkbox', { name: /Slice anyway\?/ }).check();
    await page.getByRole('button', { name: 'Slice plate', exact: true }).click();
    fixture.completeReslice();
    await expect(page.getByRole('button', { name: 'Preview', exact: true })).toHaveAttribute('aria-pressed', 'true');
    await page.getByRole('button', { name: 'First layer', exact: true }).click();
    await expect(page.getByRole('slider', { name: 'Layer', exact: true })).toHaveValue('1');
    await page.getByRole('button', { name: 'Print / Queue' }).click();
    const dispatch = page.getByRole('dialog');
    await expect(dispatch.getByRole('button', { name: /Physical device/ })).toHaveAttribute('aria-pressed', 'true');
    await expect(dispatch.getByRole('button', { name: /Other machine/ })).toHaveAttribute('aria-pressed', 'false');
    await dispatch.getByRole('button', { name: 'Close', exact: true }).click();
    if (width === 390) {
      await expect(page.getByText('Slice result · Details')).toBeVisible();
      await page.getByRole('button', { name: 'Print setup', exact: true }).click();
    }
    await expect(page.getByText('Saved to File Manager', { exact: true })).toBeVisible();
    if (width === 1280) {
      await page.getByRole('button', { name: /Plate 2/ }).click();
      await expect(page.getByRole('button', { name: 'Download slice' })).toHaveCount(0);
      await page.getByRole('button', { name: /Plate 1/ }).click();
      await expect(page.getByRole('button', { name: 'Download slice' })).toBeVisible();
    }
    await page.getByRole('checkbox', { name: 'Arrange on selected printer bed' }).uncheck();
    await expect(page.getByRole('button', { name: 'Print / Queue' })).toHaveCount(0);
    await expect(page.getByText('This is the previous slice. Slice again to save your changes.', { exact: true })).toBeVisible();
    const downloading = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Download slice', exact: true }).click();
    expect((await downloading).suggestedFilename()).toBe('edited-cube.gcode');
    expect(fixture.sliceRequests).toBe(1);
  });

  test(`a completed workbench slice visibly stays saved and downloads its exact output at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const fixture = await installFixture(page);
    await page.goto('/slicer/workbench?library_file=42&job=25');
    await expect(page.getByText('Saved to File Manager', { exact: true })).toBeVisible();
    await expect(page.getByText('edited-cube.gcode', { exact: true })).toBeVisible();
    const downloading = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Download slice', exact: true }).click();
    const download = await downloading;
    expect(download.suggestedFilename()).toBe('edited-cube.gcode');
    const stream = await download.createReadStream();
    const chunks = [];
    for await (const chunk of stream!) chunks.push(chunk);
    expect(Buffer.concat(chunks).toString()).toBe('G90\n; exact edited job 25\nG1 X10 Y20 E3\n');
    await page.reload();
    await expect(page.getByText('Saved to File Manager', { exact: true })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Open File Manager', exact: true })).toHaveAttribute('href', '/files');
    expect(fixture.sliceRequests).toBe(0);
  });

  test(`completed slice estimates remain visible in the result and print handoff at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installFixture(page);
    await page.goto('/slicer/workbench?library_file=42&job=25');
    const estimates = page.getByRole('region', { name: 'Slice estimates', exact: true });
    await expect(estimates).toHaveCount(1);
    await expect(estimates.getByText('Estimated time', { exact: true })).toBeVisible();
    await expect(estimates.getByText('1m', { exact: true })).toBeVisible();
    await expect(estimates.getByText('Estimated filament', { exact: true })).toBeVisible();
    await expect(estimates.getByText('1 g', { exact: true })).toBeVisible();
    await page.reload();
    await expect(estimates.getByText('1m', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Print saved result', exact: true }).click();
    await expect(estimates).toHaveCount(2);
    await expect(estimates.last().getByText('1m', { exact: true })).toBeVisible();
    await expect(estimates.last().getByText('1 g', { exact: true })).toBeVisible();
  });

  test(`reopening a saved slice preserves its settings and opens the toolpath at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installFixture(page);
    await page.goto('/slicer/workbench?library_file=42&job=25');
    await expect(page.getByRole('heading', { name: 'Saved slice result' })).toBeVisible();
    await expect(page.getByText('Voron 300 0.4', { exact: true })).toBeVisible();
    await expect(page.getByText('PLA 0.28', { exact: true })).toBeVisible();
    await expect(page.getByText('layer_height: 0.28', { exact: true })).toBeVisible();
    await expect(page.getByText('Position: 10, 20, 0', { exact: true })).toBeVisible();
    await expect(page.getByRole('combobox', { name: 'Physical printer' })).toHaveCount(0);
    await expect(page.getByText('Preview is stale. Slice again before printing.', { exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Print saved result' })).toBeEnabled();
    await expect(page.getByRole('slider')).toBeVisible();
    // Both extrusion moves are at Z0.28. Setup and travel add no layers.
    await expect(page.getByRole('slider')).toHaveAttribute('max', '1');
    await page.reload();
    await expect(page.getByText('layer_height: 0.28', { exact: true })).toBeVisible();
    await expect(page.getByRole('slider')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Exact historical' })).toBeVisible();
  });
}

test('a saved slice can be scrubbed between deposited layers without counting a travel hop', async ({ page }) => {
  await installFixture(page);
  await page.route('**/gcode*', route => route.fulfill({
    contentType: 'text/plain',
    body: firstLayer + 'G0 Z1.2\nG0 X10 Y10\nG0 Z0.56\nG1 X20 Y10 E3\n',
  }));
  await page.goto('/slicer/workbench?library_file=42&job=25');
  const slider = page.getByRole('slider');
  await expect(slider).toHaveAttribute('max', '2');
  await expect(slider).toHaveValue('2');
  await slider.press('ArrowLeft');
  await expect(page.getByText('1 / 2', { exact: true })).toBeVisible();
  // Keep the selected layer and resize the drawing buffer when the workbench
  // returns from a hidden panel at a different viewport width.
  const canvas = page.locator('section:has(input[type=range]) canvas');
  const initialWidth = await canvas.evaluate((el: HTMLCanvasElement) => el.width);
  await canvas.evaluate(el => { el.parentElement!.hidden = true; });
  await expect(canvas).toBeHidden();
  await page.setViewportSize({ width: 390, height: 844 });
  await canvas.evaluate(el => { el.parentElement!.hidden = false; });
  await expect(canvas).toBeVisible();
  await expect.poll(() => canvas.evaluate((el: HTMLCanvasElement, prior) => el.width > 0 && el.width < prior, initialWidth)).toBe(true);
  await expect(slider).toHaveValue('1');
  await slider.press('ArrowRight');
  await expect(page.getByText('2 / 2', { exact: true })).toBeVisible();
});

test('an archive slice downloads the completed archive artifact and links to Print Archives', async ({ page }) => {
  await installFixture(page, { archive: true });
  await page.goto('/slicer/workbench?archive=42&job=25');
  await expect(page.getByText('Saved to Print Archives', { exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open Print Archives', exact: true })).toHaveAttribute('href', '/archives');
  const downloading = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download slice', exact: true }).click();
  expect((await downloading).suggestedFilename()).toBe('edited-cube.gcode');
});

test('returning immediately after completion refreshes the saved file count', async ({ page }) => {
  const fixture = await installFixture(page, { pending: true });
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await expect(page.getByRole('heading', { name: 'Slice in progress' })).toBeVisible();
  await page.getByRole('button', { name: 'Return to source', exact: true }).click();
  const total = page.getByText('Files:', { exact: true }).locator('..');
  await expect(total).toHaveText('Files:1');
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Slice in progress' })).toBeVisible();
  fixture.completeInitial();
  await expect(page.getByRole('heading', { name: 'Saved slice result' })).toBeVisible();
  await page.getByRole('button', { name: 'Return to source', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Actions: edited-cube.gcode', exact: true })).toBeVisible();
  await expect(total).toHaveText('Files:2');
});

test('a rejected slice download explains the failure and allows retry', async ({ page }) => {
  await installFixture(page, { downloadError: true });
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await page.getByRole('button', { name: 'Download slice', exact: true }).click();
  await expect(page.getByRole('alert')).toHaveText('You cannot download this slice.');
  await expect(page.getByRole('button', { name: 'Download slice', exact: true })).toBeEnabled();
});

test('a job for another source cannot display or print its artifact here', async ({ page }) => {
  await installFixture(page, { mismatch: true });
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await expect(page.getByText('This slice job belongs to a different source.', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Print saved result' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Exact historical' })).toHaveCount(0);
});

test('print handoff labels complete-slice totals when selecting a plate subset', async ({ page }) => {
  await installFixture(page, { plate: 'all' });
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await page.getByRole('button', { name: 'Print saved result', exact: true }).click();
  await expect(page.getByText('Estimates cover the complete slice. Plate selections below may change the printed time and filament.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: /Second plate/ }).click();
  await expect(page.getByText('Estimates cover the complete slice. Plate selections below may change the printed time and filament.', { exact: true })).toBeVisible();
  const estimates = page.getByRole('region', { name: 'Slice estimates', exact: true }).last();
  await expect(estimates.getByText('1m', { exact: true })).toBeVisible();
  await expect(estimates.getByText('1 g', { exact: true })).toBeVisible();
});

test('a changed saved request cannot enable printing the old artifact', async ({ page }) => {
  await installFixture(page, { corrupt: true });
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await expect(page.getByRole('heading', { name: 'Saved slice result' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Print saved result' })).toBeDisabled();
  await expect(page.getByText('Saved settings could not be verified. Return to the source to make a new slice.', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Exact historical' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Upgrade catalog' })).toHaveCount(0);
});

for (const [plate, label] of [['default', '1'], ['all', 'All plates']] as const) {
  test(`saved ${plate} plate selection is labeled faithfully`, async ({ page }) => {
    await installFixture(page, { plate });
    await page.goto('/slicer/workbench?library_file=42&job=25');
    await expect(page.getByRole('complementary', { name: 'Saved slice settings' }).getByText(label, { exact: true })).toBeVisible();
  });
}

test('historical re-slicing stays read-only while running and requires explicit confirmation', async ({ page }) => {
  const fixture = await installFixture(page);
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await page.getByRole('button', { name: 'Exact historical' }).click();
  await expect(page.getByRole('dialog', { name: 'Confirm exact historical re-slice' })).toBeVisible();
  expect(fixture.sliceRequests).toBe(0);
  await page.getByRole('button', { name: 'Confirm re-slice' }).click();
  await expect(page.getByRole('heading', { name: 'Slice in progress' })).toBeVisible();
  await expect(page.getByRole('combobox', { name: 'Physical printer' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Print saved result' })).toBeDisabled();
  fixture.completeReslice();
  await expect(page.getByRole('heading', { name: 'Saved slice result' })).toBeVisible();
  await expect(page.getByText('layer_height: 0.28', { exact: true })).toBeVisible();
  expect(fixture.sliceRequests).toBe(1);
});

test('a saved slice with only a clockwise full circle opens in the workbench', async ({ page }) => {
  await installFixture(page);
  await page.route('**/gcode*', route => route.fulfill({
    contentType: 'text/plain', body: 'G1 X10 Y10 Z0.2\nG2 I5 J0 E1\n',
  }));
  await page.goto('/slicer/workbench?library_file=42&job=25');
  await expect(page.getByRole('slider')).toHaveAttribute('max', '1');
});

test('changing printer keeps the canvas mounted while loading bindings', async ({ page }) => {
  await installFixture(page, { fresh: true });
  await page.goto('/slicer/workbench?library_file=42');
  const canvas = page.getByRole('region', { name: 'Slicer canvas' });
  await expect(canvas).toBeVisible();
  const original = await canvas.elementHandle();
  const printer = page.getByLabel('Physical printer', { exact: true });
  await page.getByRole('button', { name: 'Print setup', exact: true }).click();
  await printer.selectOption('1');
  await page.getByLabel('Exact slicer binding').selectOption('5');
  await expect(page.getByRole('radio', { name: /Cloud filament/ })).toBeVisible();
  expect(await original.evaluate(node => node.isConnected)).toBe(true);
});

test('Focus and Dock keep the same plate and settings without covering Slice', async ({ page }) => {
  await installFixture(page, { fresh: true, processSettings: true });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/slicer/workbench?library_file=42');
  const height = page.getByRole('spinbutton', { name: 'Layer height' });
  await height.fill('0.24');
  await page.getByRole('button', { name: /Plate 2/ }).click();
  await expect(height).toHaveValue('0.18');
  await page.getByRole('button', { name: /Plate 1/ }).click();
  await expect(height).toHaveValue('0.24');
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(height).toBeHidden();
  const slice = page.getByRole('button', { name: 'Slice plate' });
  await expect(slice).toBeInViewport({ ratio: 1 });
  expect(await slice.evaluate(button => {
    const rect = button.getBoundingClientRect();
    return button.contains(document.elementFromPoint(rect.right - 20, rect.top + rect.height / 2));
  })).toBe(true);
  await page.getByRole('button', { name: 'All settings' }).click();
  await page.getByRole('searchbox', { name: 'Search all settings' }).fill('layer_height');
  await expect(height).toHaveValue('0.24');
  await page.getByRole('button', { name: 'Modified', exact: true }).click();
  await page.getByRole('button', { name: 'Reset Layer height' }).click();
  await expect(page.getByText('No matching settings.')).toBeVisible();
  await page.getByRole('button', { name: 'Done' }).click();
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(height).toHaveValue('0.18');
});

test('hiding a part changes the prepared 3MF without reloading the model', async ({ page }) => {
  await installFixture(page, { fresh: true });
  const zip = new JSZip();
  const part = (id: number) => `<object id="${id}" type="model"><mesh><vertices>
    <vertex x="0" y="0" z="0"/><vertex x="20" y="0" z="0"/>
    <vertex x="0" y="20" z="0"/><vertex x="0" y="0" z="20"/>
    </vertices><triangles><triangle v1="0" v2="1" v3="2"/><triangle v1="0" v2="3" v3="1"/>
    <triangle v1="0" v2="2" v3="3"/><triangle v1="1" v2="3" v3="2"/></triangles></mesh></object>`;
  zip.file('3D/3dmodel.model', `<model unit="millimeter"><resources>${part(1)}${part(2)}</resources>
    <build><item objectid="1"/><item objectid="2" transform="1 0 0 0 1 0 0 0 1 35 0 0"/></build></model>`);
  const body = await zip.generateAsync({ type: 'nodebuffer' });
  let downloads = 0;
  await page.route('**/files/42/download*', route => {
    downloads++;
    return route.fulfill({ body });
  });
  await page.route('**/files/42/plates', route => route.fulfill({ json: {
    plates: [{ index: 1, objects: ['Left', 'Right'], object_ids: ['1', '2'], filaments: [] }],
  } }));
  await page.goto('/slicer/workbench?library_file=42');
  const canvas = page.getByRole('region', { name: 'Slicer canvas' }).locator('canvas');
  await expect(page.getByRole('button', { name: 'Zoom in' })).toBeVisible();
  await page.getByRole('button', { name: 'All settings' }).click();
  await page.getByRole('button', { name: 'object', exact: true }).click();
  const before = await canvas.screenshot();
  await page.getByRole('button', { name: 'Hide Left' }).click();
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  await page.getByRole('button', { name: 'Show Left' }).click();
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(true);
  expect(downloads).toBe(1);
});

test('Modified keeps the active number through the inherited value until blur', async ({ page }) => {
  await installFixture(page, { fresh: true, processSettings: true });
  await page.goto('/slicer/workbench?library_file=42');
  const height = page.getByRole('spinbutton', { name: 'Layer height', exact: true });
  await height.fill('0.28');
  await page.getByRole('button', { name: 'All settings' }).click();
  await page.getByRole('button', { name: 'Modified', exact: true }).click();
  await height.selectText();
  await height.pressSequentially('0.185');
  await expect(height).toHaveValue('0.185');
  await height.fill('0.18');
  await height.press('Tab');
  await expect(height).toHaveCount(0);
});

test('measurement units are announced separately from the setting name', async ({ page }) => {
  await installFixture(page, { fresh: true, processSettings: true });
  await page.goto('/slicer/workbench?library_file=42');
  await expect(page.getByRole('spinbutton', { name: 'Layer height', exact: true })).toHaveAccessibleDescription(/mm/);
});

test('desktop reports a failed printer catalog before selection', async ({ page }) => {
  await installFixture(page, { fresh: true });
  await page.route(/\/printers\/?$/, route => route.fulfill({ status: 500, json: { detail: 'Unavailable' } }));
  await page.goto('/slicer/workbench?library_file=42');
  await page.getByRole('button', { name: 'Review catalog error' }).click({ timeout: 5000 });
  await expect(page.getByRole('group', { name: 'Installed printer slicer selection' }).getByRole('alert')).toBeVisible();
});

test('mobile settings return focus and exclude covered plates from keyboard navigation', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installFixture(page, { fresh: true, processSettings: true });
  await page.goto('/slicer/workbench?library_file=42');
  for (const name of ['All settings', 'Print setup']) {
    const trigger = page.getByRole('button', { name, exact: true });
    const plate = page.getByRole('button', { name: /Plate 2/ });
    await expect(plate).toBeVisible();
    await trigger.press('Enter');
    const done = page.getByRole('button', { name: 'Done', exact: true });
    await expect(done).toBeFocused();
    // Inert elements can still be located in the DOM but must reject focus.
    await plate.evaluate(button => button.focus());
    await expect(done).toBeFocused();
    await done.press('Enter');
    await expect(trigger).toBeFocused();
  }
});

test('mobile sheets hide Move and restore the pending transform on close', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await installFixture(page, { fresh: true, processSettings: true });
  await page.goto('/slicer/workbench?library_file=42');
  await page.getByRole('button', { name: /Plate 2/ }).click();
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  const x = page.getByRole('spinbutton', { name: 'x', exact: true, includeHidden: true });
  await x.fill('12');
  for (const name of ['Print setup', 'All settings']) {
    await page.getByRole('button', { name, exact: true }).click();
    await expect(x).toBeHidden({ timeout: 2000 });
    await page.getByRole('button', { name: 'Done', exact: true }).click();
    await expect(x).toBeVisible();
    await expect(x).toHaveValue('12');
  }
});

test('short landscape screens can reach the last transform axis', async ({ page }) => {
  await page.setViewportSize({ width: 667, height: 375 });
  await installFixture(page, { fresh: true });
  await page.goto('/slicer/workbench?library_file=42');
  await page.getByRole('button', { name: /Plate 2/ }).click();
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  const z = page.getByRole('spinbutton', { name: 'z', exact: true });
  // A locator click auto-scrolls even overflow:hidden. Exercise user scrolling first.
  await page.getByRole('heading', { name: 'Move' }).hover();
  await page.mouse.wheel(0, 300);
  await expect(z).toBeInViewport({ ratio: 1, timeout: 2000 });
  await z.click();
});

test('returning to a translated plate frames its restored geometry', async ({ page }) => {
  await installFixture(page, { fresh: true });
  await page.route('**/files/42', route => route.fulfill({ json: { id: 42, filename: 'cube.stl' } }));
  await page.route('**/files/42/download*', route => route.fulfill({ path: '../rust/layercove-rs/tests/fixtures/cube.stl' }));
  await page.goto('/slicer/workbench?library_file=42');
  const canvas = page.getByRole('region', { name: 'Slicer canvas' }).locator('canvas');
  const plate = page.getByRole('button', { name: /Plate 2/ });
  await plate.click();
  await expect(page.getByRole('button', { name: 'Reset view' })).toBeVisible();
  // Compare just the center of the bed view, excluding overlays and edge antialiasing.
  const centerPixel = async () => {
    const box = await canvas.boundingBox();
    if (!box) throw new Error('Missing model canvas');
    return page.screenshot({ clip: {
      x: Math.floor(box.x + box.width / 2), y: Math.floor(box.y + box.height / 2), width: 1, height: 1,
    } });
  };
  const centered = await centerPixel();
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  await page.getByRole('spinbutton', { name: 'x', exact: true }).fill('80');
  await page.getByRole('button', { name: 'Close transform' }).click();
  await expect.poll(centerPixel).not.toEqual(centered);
  await page.getByRole('button', { name: /Plate 1/ }).click();
  await plate.click();
  await expect.poll(centerPixel).toEqual(centered);
});

for (const { width, source, replacement, active } of [
  { width: 1280, source: 'PLA', replacement: 'PETG', active: 2 },
  { width: 390, source: 'PLA', replacement: 'TPU', active: 1 },
  { width: 1280, source: 'PETG', replacement: 'ASA', active: 1 },
]) {
  test(`Bambu setup overrides ${source} with ${replacement} at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const fixture = await installFixture(page, { fresh: true });
    const profiles = ['Fine', `Elegoo ${source}`, `Basic ${source}`, `Voron ${source}`, `Generic ${replacement}`].map((display_name, i) => ({
      profile_id: i + 2, revision_id: i + 12, source: 'local', remote_profile_id: String(i + 2),
      profile_type: i ? 'filament' : 'process', display_name, compatibility_metadata: i ? { filament_type: i === 4 ? replacement : source } : {},
      classification: { group: i === 3 ? 'other_installed_printers' : 'selected_printer', selectable: i !== 3,
        auto_selectable: i !== 3, acknowledgement_required: false, reason_codes: [], reason_details: [] },
    }));
    await page.route('**/api/**', async route => {
      const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
      if (path.endsWith('/printers')) return route.fulfill({ json: [{ id: 1, name: 'Douglas', provider: 'bambu', is_active: true }] });
      if (path.endsWith('/slicer/catalog/profiles')) return route.fulfill({ json: [{ ...profiles[0], profile_id: 1, revision_id: 11, profile_type: 'printer', remote_profile_id: '1' }, ...profiles] });
      if (path.endsWith('/classification')) return route.fulfill({ json: {
        selected_printer: profiles.filter(p => p.classification.selectable), other_installed_printers: [profiles[3]], unclassified: [], incompatible: [],
      } });
      if (path.endsWith('/filament-requirements')) return route.fulfill({ json: {
        filaments: [1, 2, 3].map(slot_id => ({ slot_id, type: source, color: '', used_in_plate: slot_id <= active })),
      } });
      await route.fallback();
    });
    await page.goto('/slicer/workbench?library_file=42');
    await page.getByRole('button', { name: 'Print setup', exact: true }).click();
    await page.getByLabel('Physical printer', { exact: true }).selectOption('1');
    await page.getByLabel('Exact slicer binding').selectOption('5');
    await expect(page.getByRole('radio', { name: /Basic / })).toHaveCount(active);
    for (let slot = 1; slot <= active; slot++) {
      await expect(page.getByRole('group', { name: `Filament ${slot}`, exact: true }))
        .toHaveAccessibleDescription(`File material: ${source}`);
    }
    await expect(page.getByRole('radio', { name: /Voron / })).toHaveCount(0);
    const alternative = page.getByRole('radio', { name: new RegExp(`Generic ${replacement}`) });
    await expect(alternative).toHaveCount(active);
    await alternative.first().check();
    if (active > 1) {
      await expect(alternative.last()).not.toBeChecked();
      await page.getByRole('button', { name: /Apply Generic/ }).click();
      await expect(alternative.last()).toBeChecked();
    }
    await expect(page.getByRole('button', { name: 'Slice plate', exact: true, includeHidden: true })).toBeDisabled();
    await page.getByRole('checkbox', { name: new RegExp(`${source}.*${replacement}`) }).check();
    await page.getByRole('button', { name: /Show all filament profiles/ }).first().click();
    await expect(page.getByRole('radio', { name: /Voron / }).first()).toBeDisabled();
    await page.getByRole('button', { name: 'Done', exact: true }).click();
    await page.getByRole('button', { name: 'Slice plate', exact: true }).click();
    await expect.poll(() => fixture.sliceRequest).toMatchObject({
      destination_artifact_kind: 'bambu_3mf', catalog_filament_profile_ids: active === 1 ? [6, 6, 6] : [6, 6, 3],
    });
  });
}
