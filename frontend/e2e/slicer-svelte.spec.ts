import { expect, test } from './test';

test.use({ serviceWorkers: 'block' });

// The workbench and calibration surfaces share the same disconnected preview catalog.
test.beforeEach(async ({ page }) => {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
      if (path.endsWith('/slice-jobs/321'))
        return route.fulfill({ status: 404, json: { detail: 'Slice job not found' } });
      let json: unknown = [];
      if (path.endsWith('/auth/status')) json = { auth_enabled: false, requires_setup: false };
      if (path.endsWith('/settings')) json = { check_updates: false };
      if (path.endsWith('/printers'))
        json = [{ id: 12, name: 'Preview printer', provider: 'moonraker', is_active: false }];
      if (path.endsWith('/printers/12/status')) json = { ams: [] };
      if (path.endsWith('/slicer/catalog/profiles'))
        json = [
          {
            profile_id: 7,
            revision_id: 17,
            profile_type: 'filament',
            active: true,
            source: 'local',
            display_name: 'PLA',
          },
        ];
      if (path.endsWith('/slicer/catalog/bindings'))
        json = [
          {
            id: 5,
            is_active: true,
            profile_name: 'Preview 0.4 mm',
            expected_nozzle_diameter: 0.4,
            tool_index: 0,
            printer_id: 12,
            readiness: { reason_codes: [] },
          },
        ];
      if (path.endsWith('/classification')) json = { selected_printer: [] };
      if (path.endsWith('/revisions/17')) json = { content: { filament_flow_ratio: ['1'] } };
      if (path.includes('/slicer/') && /schema|capabilities/.test(path))
        json = {
          schema_hash: 'a'.repeat(64),
          capabilities: { process_schema: true, model_state: true },
          engine: { name: 'OrcaSlicer', version: '2.4.2' },
          pages: [],
          scopes: {},
          options: [],
          samples: {},
        };
      if (path.endsWith('/files/14')) json = { id: 14, filename: 'case.step' };
      if (path.endsWith('/files/14/plates'))
        json = {
          plates: [
            { index: 1, name: 'Base plate', objects: ['Base'], object_ids: ['base'], filaments: [] },
            { index: 2, name: 'Lid plate', objects: ['Lid'], object_ids: ['lid'], filaments: [] },
          ],
        };
      await route.fulfill({ json });
    },
  );
});

test('a resumed calibration saves a percentage flow tile as an absolute ratio', async ({ page }) => {
  const session = {
    id: 8,
    version: 3,
    printer_id: 12,
    filament_profile_id: 7,
    filament_revision_id: 17,
    nozzle_diameter: 0.4,
    tool_index: 0,
    results: { temperature: 210 },
    parameters: {},
    setting_limits: {},
    prints: {},
    runs: {},
    saved_profile_id: null,
  };
  const writes: unknown[] = [];
  await page.route(
    (url) => url.pathname.includes('/calibration/sessions'),
    async (route) => {
      const req = route.request();
      const path = new URL(req.url()).pathname.replace(/\/$/, '');
      let json: unknown = [];
      if (path.endsWith('/calibration/sessions')) json = [session];
      if (path.endsWith('/calibration/sessions/8')) json = session;
      if (path.includes('/calibration/') && req.method() !== 'GET') {
        writes.push([path, req.postDataJSON()]);
        if (path.endsWith('/parameters/flow_rate')) {
          session.parameters = { flow_rate: { flow_pattern: 'pass2', baseline: 0.98 } };
        } else if (path.endsWith('/results/flow_rate')) {
          Object.assign(session.results, { flow_rate: 0.8918 });
        } else {
          return route.fulfill({ status: 405 });
        }
        session.version++;
        json = session;
      }
      await route.fulfill({ json });
    },
  );
  await page.goto('/profiles?calibration=guided&calibrationSession=8');
  const baseline = page.getByLabel('Baseline value (ratio)');
  await expect(baseline).toHaveValue('1');
  await page.getByLabel('Flow pattern').selectOption('pass2');
  await baseline.fill('0.98');
  await page.getByRole('button', { name: 'Save test values' }).click();
  const tile = page.getByLabel('Which labelled tile looks best?');
  await expect(tile).toBeEnabled();
  await tile.selectOption('-9');
  await expect(tile).toHaveValue('-9');
  await expect(page.getByLabel('Custom result (ratio)')).toHaveValue('0.8918');
  await page.getByRole('button', { name: 'Use value' }).click();
  await expect(page.getByText('Result recorded', { exact: true })).toBeVisible();
  expect(writes).toEqual([
    [
      '/api/v1/calibration/sessions/8/parameters/flow_rate',
      { version: 3, flow_pattern: 'pass2', baseline: 0.98 },
    ],
    ['/api/v1/calibration/sessions/8/results/flow_rate', { version: 4, value: 0.8918 }],
  ]);
});

test('plate selection scopes transforms and locks, with keyboard sidebar resizing', async ({ page }) => {
  await page.goto('/slicer/workbench?library_file=14');
  const sidebar = page.getByRole('separator', { name: 'Resize settings sidebar' });
  await sidebar.press('ArrowRight');
  await expect(sidebar).toHaveAttribute('aria-valuenow', '416');
  const axis = page.getByRole('spinbutton', { name: 'x', exact: true });
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  await axis.fill('12.5');
  const arrange = page.getByRole('checkbox', { name: 'Arrange on selected printer bed' });
  await expect(arrange).not.toBeChecked();
  await page.getByRole('button', { name: 'Rotate', exact: true }).click();
  await axis.fill('90');
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  await expect(axis).toHaveValue('12.5');
  await page.getByRole('button', { name: 'All settings', exact: true }).click();
  await page.getByRole('button', { name: 'object', exact: true }).click();
  await page.getByRole('button', { name: 'Lock Base' }).click();
  await expect(axis).toHaveCount(0);
  await page.getByRole('button', { name: /Lid plate/ }).click();
  await expect(page.getByRole('button', { name: 'Lock Lid' })).toBeVisible();
  await expect(axis).toHaveValue('0');
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await expect(arrange).toBeChecked();
  await page.getByRole('button', { name: 'All settings', exact: true }).click();
  await page.getByRole('button', { name: /Base plate/ }).click();
  await page.getByRole('button', { name: 'Unlock Base' }).click();
  await expect(axis).toHaveValue('12.5');
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await expect(arrange).not.toBeChecked();
});

test('a missing saved job does not silently reopen an editable workbench', async ({ page }) => {
  const missing = page.waitForResponse((r) => r.url().endsWith('/slice-jobs/321') && r.status() === 404);
  await page.goto('/slicer/workbench?library_file=14&job=321');
  await missing;
  await expect(page.getByText('The saved slice job is no longer available.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Slice plate' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Print saved result' })).toHaveCount(0);
});

test('calibration shows its automatic printer profile and allows a different nozzle', async ({ page }) => {
  await page.goto('/profiles?calibration=guided');
  const printer = page.getByLabel('Printer', { exact: true });
  const binding = page.getByLabel('Printer profile', { exact: true });
  const nozzle = page.getByLabel('Nozzle diameter (mm)');
  await printer.selectOption('12');
  await expect(nozzle).toHaveValue('0.4');
  await expect(printer).toHaveValue('12');
  await expect(binding).toHaveValue('5');
  await binding.selectOption('');
  await nozzle.fill('0.6');
  await expect(nozzle).toHaveValue('0.6');
  await expect(binding).toHaveValue('');
});

test('the compatibility mapping editor retains both choices before submission', async ({ page }) => {
  await page.goto('/profiles?tab=catalog');
  const printer = page.getByLabel('Physical printer', { exact: true });
  const profile = page.getByLabel('Catalog profile', { exact: true });
  await printer.selectOption('12');
  await profile.selectOption('7');
  await expect(page.getByRole('button', { name: 'Create mapping' })).toBeEnabled();
  await expect(printer).toHaveValue('12');
  await expect(profile).toHaveValue('7');
});

test('the cloud preset editor keeps a usable draft when JSON is not a settings object', async ({ page }) => {
  const writes: string[] = [];
  await page.route(
    (url) => url.pathname.includes('/api/v1/cloud/'),
    async (route) => {
      const path = new URL(route.request().url()).pathname;
      if (route.request().method() !== 'GET') {
        writes.push(path);
        return route.fulfill({ status: 405 });
      }
      const preset = { name: 'Preview PLA', type: 'filament', setting_id: 'GFSA00' };
      const json = path.endsWith('/status')
        ? { is_authenticated: true, email: 'preview@example.test' }
        : path.endsWith('/settings')
          ? { filament: [preset], process: [], printer: [] }
          : path.endsWith('/fields/filament')
            ? { fields: [] }
            : { ...preset, setting: { nozzle_temperature: ['210'] } };
      await route.fulfill({ json });
    },
  );
  await page.goto('/profiles');
  await page.getByRole('button', { name: 'New Preset', exact: true }).click();
  await page.getByLabel('Base Preset', { exact: true }).selectOption('GFSA00');
  await page.getByLabel('Preset Name', { exact: true }).fill('Trial');
  await page.getByRole('button', { name: 'JSON', exact: true }).click();
  const draft = page.getByLabel('JSON', { exact: true });
  const create = page.getByRole('button', { name: 'Create', exact: true });
  await expect(create).toBeEnabled();
  await draft.fill('null');
  await expect(create).toBeDisabled();
  await draft.fill('{"inherits":"Preview PLA","nozzle_temperature":["215"]}');
  await expect(create).toBeEnabled();
  await page.getByRole('button', { name: 'Common', exact: true }).click();
  await expect(page.getByText('nozzle_temperature: 215')).toBeVisible();
  expect(writes).toEqual([]);
});
