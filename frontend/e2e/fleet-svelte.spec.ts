import { test, expect } from './test';
import type { Page, WebSocketRoute } from '@playwright/test';

test.use({ serviceWorkers: 'block' });

async function mockFleet(page: Page, readOnly = false) {
  const printer = {
    id: 21,
    name: 'Workshop Voron',
    provider: 'moonraker',
    model: 'Voron 2.4',
    is_active: true,
    auto_archive: true,
    nozzle_count: 1,
    external_camera_enabled: false,
    capabilities: {
      camera: false,
      ams: false,
      upload_gcode: true,
      start_print: true,
      extruder_temperature: true,
      bed_temperature: false,
      chamber_temperature: false,
    },
  };
  const writes: { path: string; query: URLSearchParams; body: unknown }[] = [];
  const socket = Promise.withResolvers<WebSocketRoute>();
  await page.routeWebSocket(
    (url) => url.pathname === '/api/v1/ws',
    (ws) => socket.resolve(ws),
  );
  if (readOnly) await page.addInitScript(() => sessionStorage.setItem('auth_token', 'fixture'));
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.replace(/^\/api\/v1/, '').replace(/\/$/, '');
      if (['/auth/ws-token', '/auth/media-token', '/printers/camera/stream-token'].includes(path)) {
        return route.fulfill({ json: { token: 'fixture' } });
      }
      const job = { id: 45, filename: 'widget.gcode', file_type: 'gcode', metadata: {} };
      if (request.method() !== 'GET') {
        const body =
          request.headers()['content-type']?.includes('application/json') && request.postData()
            ? request.postDataJSON()
            : undefined;
        writes.push({ path, query: url.searchParams, body });
        if (path === '/printers/21/temperature/nozzle') return route.fulfill({ json: { success: true } });
        if (path === '/library/files') return route.fulfill({ json: job });
        if (path === '/queue/material-check')
          return route.fulfill({
            json: {
              supports_ams: false,
              external_spool: true,
              filaments: [],
              blocking: [],
              advisories: [],
              confirmation_key: null,
            },
          });
        if (path === '/queue') return route.fulfill({ json: { ...body, id: 501, status: 'pending' } });
        if (path === '/printers/diagnostic') {
          return route.fulfill({ json: { overall: 'fail', checks: [{ id: 'tcp', status: 'fail' }] } });
        }
        if (path === '/printers') return route.fulfill({ json: { ...body, id: 22 } });
        if (path.startsWith('/discovery')) return route.fulfill({ json: {} });
        return route.fulfill({ status: 405, json: { detail: 'Unexpected write' } });
      }
      const responses: Record<string, unknown> = {
        '/auth/status': { auth_enabled: readOnly, requires_setup: false },
        '/auth/me': { id: 1, username: 'observer', permissions: ['printers:read'], groups: [] },
        '/settings': { check_updates: false },
        '/printers': [printer],
        '/slicer/presets': { standard: { printer: [] } },
        '/printers/21': printer,
        '/printers/21/status': {
          connected: true,
          state: new URL(page.url()).pathname.includes('overlay') ? 'RUNNING' : 'IDLE',
          current_print: 'widget.gcode',
          progress: 13,
          temperatures: { nozzle: 24, bed: 22 },
          ams: [],
          vt_tray: [],
        },
        '/library/files/45': job,
        '/library/files/45/plates': { plates: [] },
        '/library/files/45/filament-requirements': { filaments: [] },
        '/discovery/info': { is_docker: false, subnets: ['192.0.2.0/24'] },
        '/discovery/scan/status': { running: false, total: 1, scanned: 1 },
        '/discovery/printers': [
          { serial: 'FIXTURE00000001', ip_address: '198.51.100.10', name: 'Studio', model: 'P1S' },
        ],
      };
      return route.fulfill({ json: responses[path] ?? [] });
    },
  );
  return { writes, socket: socket.promise };
}

async function controls(page: Page) {
  await page.goto('/');
  await page.getByRole('button', { name: 'Open controls', exact: true }).click();
  const card = page.locator('#printer-card-21');
  await expect(card).toBeVisible();
  return card;
}

async function openSubnetScan(page: Page) {
  await page.goto('/');
  await page.getByRole('button', { name: 'Add Printer', exact: true }).click();
  // The text field is replaced once discovery info supplies the available subnets.
  await page.getByRole('combobox', { name: 'Subnet to scan' }).selectOption({ label: 'Custom subnet...' });
  await page.getByLabel('Custom subnet (CIDR)').fill('198.51.100.0/24');
  await page.getByRole('button', { name: 'Scan Subnet for Printers' }).click();
}

test('LAN discovery follows the worker status and releases the button after an error', async ({ page }) => {
  await mockFleet(page);
  await page.route('**/discovery/status*', route =>
    route.fulfill({ json: { running: false, error: 'Worker could not open the listener' } }));
  await page.goto('/');
  await page.getByRole('button', { name: 'Add Printer', exact: true }).click();
  const discover = page.getByRole('button', { name: 'Discover Printers on Network' });
  await discover.click();
  await expect(page.getByText('Worker could not open the listener')).toBeVisible({ timeout: 3500 });
  await expect(discover).toBeEnabled();
});

test('a failed subnet status request eventually restores Scan', async ({ page }) => {
  await mockFleet(page);
  await page.route('**/discovery/scan/status*', route =>
    route.fulfill({ status: 503, json: { detail: 'Status offline' } }));
  await openSubnetScan(page);
  await expect(page.getByText('Status offline')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Scan Subnet for Printers' })).toBeEnabled();
});

test('Escape dismisses only the diagnostic and preserves the add form', async ({ page }) => {
  await mockFleet(page);
  await openSubnetScan(page);
  await page.getByRole('button', { name: /Studio/ }).click();
  await page.getByLabel('Access Code', { exact: true }).fill('12345678');
  await page.getByRole('button', { name: 'Run diagnostic' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByLabel('Serial Number')).toHaveValue('FIXTURE00000001');
});

test('cancelling an in-flight preflight cannot add a printer', async ({ page }) => {
  const { writes } = await mockFleet(page);
  const pending = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route('**/printers/diagnostic*', async route => {
    pending.resolve();
    await release.promise;
    await route.fulfill({ json: { overall: 'ok', checks: [] } });
  });
  await openSubnetScan(page);
  await page.getByRole('button', { name: /Studio/ }).click();
  await page.getByLabel('Access Code', { exact: true }).fill('12345678');
  await page.locator('form').getByRole('button', { name: 'Add Printer', exact: true }).click();
  await pending.promise;
  await page.keyboard.press('Escape');
  await expect(page.getByLabel('Serial Number')).toHaveCount(0);
  const completed = page.waitForResponse('**/printers/diagnostic*');
  release.resolve();
  await (await completed).finished();
  await page.getByRole('button', { name: 'Add Printer', exact: true }).click();
  await expect(page.getByLabel('Serial Number')).toBeVisible();
  expect(writes.filter(w => w.path === '/printers')).toEqual([]);
});

test('discovery fills the form and failed diagnostics require an explicit override', async ({ page }) => {
  const { writes } = await mockFleet(page);
  await openSubnetScan(page);
  await page.getByRole('button', { name: /Studio/ }).click();
  expect(writes.find((w) => w.path === '/discovery/scan')?.body).toMatchObject({ subnet: '198.51.100.0/24' });
  await expect(page.getByLabel('Serial Number')).toHaveValue('FIXTURE00000001');
  await page.getByLabel('Access Code', { exact: true }).fill('12345678');
  await page.locator('form').getByRole('button', { name: 'Add Printer', exact: true }).click();
  const override = page.getByRole('button', { name: 'Save anyway' });
  await expect(override).toBeVisible();
  expect(writes.filter((w) => w.path === '/printers')).toEqual([]);
  await override.click();
  await expect(override).toBeHidden();
  expect(writes.filter((w) => w.path === '/printers').map((w) => w.body)).toEqual([
    expect.objectContaining({
      name: 'Studio',
      ip_address: '198.51.100.10',
      serial_number: 'FIXTURE00000001',
    }),
  ]);
});

test('partial live updates retain state and the temperature chooser targets one printer', async ({
  page,
}) => {
  const { writes, socket } = await mockFleet(page);
  const card = await controls(page);
  await expect(card.getByText('24°C', { exact: true })).toBeVisible();
  (await socket).send(
    JSON.stringify({
      type: 'printer_status',
      printer_id: 21,
      data: { temperatures: { nozzle: 32, bed: 22 } },
    }),
  );
  await expect(card.getByText('32°C', { exact: true })).toBeVisible();
  await card.getByRole('button', { name: 'Nozzle', exact: true }).press('Enter');
  await expect(page.getByText('Set Nozzle Temperature', { exact: true })).toBeVisible();
  await page.getByRole('spinbutton').fill('135');
  await page.getByRole('button', { name: 'Apply', exact: true }).click();
  await expect(page.getByText('Set Nozzle Temperature', { exact: true })).toBeHidden();
  expect(writes.map((w) => [w.path, w.query.get('nozzle'), w.query.get('target')])).toEqual([
    ['/printers/21/temperature/nozzle', '0', '135'],
  ]);
});

test('read-only access keeps controls and uploads unavailable', async ({ page }) => {
  const { writes } = await mockFleet(page, true);
  const card = await controls(page);
  await expect(card.getByRole('button', { name: 'Print', exact: true })).toBeDisabled();
  await card.getByText('24°C', { exact: true }).click();
  await expect(page.getByText('Set Nozzle Temperature')).toHaveCount(0);
  expect(writes).toEqual([]);
});

test('print from the card opens dispatch for the uploaded file and selected printer', async ({ page }) => {
  const { writes } = await mockFleet(page);
  const card = await controls(page);
  await card.getByRole('button', { name: 'Print', exact: true }).click();
  await page.locator('input[type=file]').setInputFiles({
    name: 'widget.gcode',
    mimeType: 'text/plain',
    buffer: Buffer.from('; empty fixture'),
  });
  const dialog = page.getByRole('dialog').filter({ hasText: 'widget.gcode' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText(/Workshop Voron/)).toBeVisible();
  await expect.poll(() => writes.find((w) => w.path === '/queue/material-check')?.body).toMatchObject({
    printer_id: 21,
    library_file_id: 45,
  });
  await dialog.getByRole('button', { name: 'Print', exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(writes.filter((w) => w.path === '/queue').map((w) => w.body)).toEqual([
    expect.objectContaining({ printer_id: 21, library_file_id: 45, cleanup_library_after_dispatch: true }),
  ]);
});

test('overlay accepts live status patches with camera and filename hidden', async ({ page }) => {
  const { socket } = await mockFleet(page);
  await page.goto('/overlay/21?camera=false&show=printer,progress');
  await expect(page.getByText('Workshop Voron')).toBeVisible();
  await expect(page.getByText('13%')).toBeVisible();
  await expect(page.getByRole('img', { name: 'LayerCove' })).toBeVisible();
  await expect(page.locator('img[src*="/camera/stream"]')).toHaveCount(0);
  await expect(page.getByText('widget')).toHaveCount(0);
  (await socket).send(JSON.stringify({ type: 'printer_status', printer_id: 21, data: { progress: 42 } }));
  await expect(page.getByText('42%')).toBeVisible();
});

test('firmware upload keeps polling until the printer reports completion', async ({ page }) => {
  await mockFleet(page);
  await page.route(
    (url) => url.pathname.replace(/\/$/, '') === '/api/v1/printers',
    (route) =>
      route.fulfill({
        json: [
          {
            id: 21,
            name: 'Studio',
            provider: 'bambu',
            model: 'X1C',
            is_active: true,
            nozzle_count: 1,
            capabilities: { camera: false, ams: false, firmware_information: true },
          },
        ],
      }),
  );
  await page.route('**/api/v1/firmware/updates/21**', (route) => {
    const url = new URL(route.request().url());
    const body = url.pathname.endsWith('/upload/status')
      ? { status: 'complete', message: 'Fixture uploaded', progress: 100 }
      : url.pathname.endsWith('/upload')
        ? { started: true }
        : url.pathname.endsWith('/prepare')
          ? { can_proceed: true, errors: [] }
          : { current_version: '1.2.3', latest_version: '1.2.4', update_available: true };
    return route.fulfill({ json: body });
  });
  const card = await controls(page);
  await card.getByRole('button', { name: '1.2.3' }).click();
  await page.getByRole('button', { name: /upload firmware/i }).click();
  await expect(page.getByText('Fixture uploaded', { exact: true })).toBeVisible();
});

test('Bambu controls show the active spool and humidity history, then confirm pause', async ({ page }) => {
  await mockFleet(page);
  await page.route(
    (url) => url.pathname.replace(/\/$/, '') === '/api/v1/printers',
    (route) =>
      route.fulfill({
        json: [
          {
            id: 21,
            name: 'Studio',
            provider: 'bambu',
            model: 'X1C',
            is_active: true,
            nozzle_count: 1,
            capabilities: { camera: false, ams: true, pause: true },
          },
        ],
      }),
  );
  await page.route('**/printers/21/status', (route) =>
    route.fulfill({
      json: {
        connected: true,
        state: 'RUNNING',
        progress: 10,
        current_print: 'cube',
        ams_mapping: [0],
        tray_now: 0,
        ams: [
          {
            id: 0,
            humidity: 36,
            temp: 25,
            tray: [
              { id: 0, tray_type: 'PLA', tray_color: '112233FF', remain: 45 },
              { id: 1 },
              { id: 2 },
              { id: 3 },
            ],
          },
        ],
        vt_tray: [],
      },
    }),
  );
  await page.route('**/ams-history/21/0?*', (route) =>
    route.fulfill({
      json: {
        data: [
          { recorded_at: new Date(Date.now() - 600000).toISOString(), humidity: 41, temperature: 24 },
          { recorded_at: new Date().toISOString(), humidity: 36, temperature: 25 },
        ],
      },
    }),
  );
  let pauses = 0;
  await page.route('**/printers/21/print/pause', (route) => {
    pauses++;
    return route.fulfill({ json: { success: true } });
  });
  const card = await controls(page);
  await expect(card.getByText('P1', { exact: true })).toBeVisible();
  await card.getByRole('button', { name: '36%', exact: true }).click();
  const plot = page.getByRole('img', { name: 'Humidity', exact: true });
  await expect(plot).toBeVisible();
  await expect(plot.locator('polyline')).toHaveAttribute('points', /\d+,\d+(?:\.\d+)?\s+\d+(?:\.\d+)?,\d+/);
  await page.keyboard.press('Escape');
  await expect(plot).toBeHidden();
  await card.getByRole('button', { name: 'Pause', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: /pause/i });
  await expect(dialog).toBeVisible();
  expect(pauses).toBe(0);
  await dialog.getByRole('button', { name: /pause/i }).click();
  await expect.poll(() => pauses).toBe(1);
});

test('dual nozzle controls send only valid submissions to the selected side', async ({ page }) => {
  const { writes } = await mockFleet(page);
  await page.route('**/printers/21/status', (route) =>
    route.fulfill({ json: { connected: true, state: 'IDLE', temperatures: { nozzle: 24, nozzle_2: 25 } } }),
  );
  const release = Promise.withResolvers<void>();
  let requestCount = 0;
  await page.route('**/printers/21/temperature/nozzle?*', async (route) => {
    requestCount++;
    await release.promise;
    await route.fallback();
  });
  const card = await controls(page);
  const open = card.getByRole('button', { name: 'Nozzle', exact: true });
  await open.press('Enter');
  const inputs = page.getByRole('spinbutton');
  await expect(inputs).toHaveCount(2);
  const submit = (side: number) => inputs.nth(side).evaluate((input) =>
    input.closest('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })));
  await submit(0);
  await inputs.nth(1).fill('350');
  await submit(1);
  await inputs.nth(0).fill('205');
  await inputs.nth(0).press('Enter');
  await expect(page.getByRole('button', { name: 'Apply', exact: true }).first()).toBeDisabled();
  await inputs.nth(1).fill('220');
  await submit(1);
  release.resolve();
  await expect(inputs).toHaveCount(0);
  await open.press('Enter');
  await inputs.nth(1).fill('215');
  await inputs.nth(1).press('Enter');
  await expect(inputs).toHaveCount(0);
  expect(requestCount).toBe(2);
  expect(writes.map(({ query }) => [query.get('nozzle'), query.get('target')])).toEqual([
    ['1', '205'],
    ['0', '215'],
  ]);
});

test('failed chamber light setup leaves calibration available for retry', async ({ page }) => {
  await mockFleet(page);
  await page.route((url) => url.pathname.replace(/\/$/, '') === '/api/v1/printers', (route) =>
    route.fulfill({ json: [{
      id: 21, name: 'Studio', provider: 'bambu', model: 'X1C', is_active: true,
      capabilities: { plate_selection: true, chamber_light: true },
    }] }),
  );
  await page.route('**/printers/21/status', (route) =>
    route.fulfill({ json: { connected: true, state: 'IDLE', chamber_light: false, ams: [], vt_tray: [] } }),
  );
  await page.route('**/printers/21/chamber-light?*', (route) =>
    route.fulfill({ status: 503, json: { detail: 'Light unavailable' } }),
  );
  const card = await controls(page);
  const manage = card.getByTitle('Manage plate detection calibration');
  const response = page.waitForResponse('**/printers/21/chamber-light?on=true');
  await manage.click();
  await response;
  await expect(manage).toBeEnabled();
});

test('auto power-off and direct power use independent permissions', async ({ page }) => {
  await mockFleet(page, true);
  await page.route('**/auth/me', (route) => route.fulfill({ json: {
    id: 1, username: 'operator', permissions: ['printers:read', 'smart_plugs:read', 'smart_plugs:update'], groups: [],
  } }));
  await page.route('**/smart-plugs/by-printer/21', (route) =>
    route.fulfill({ json: { id: 5, name: 'Workshop power', auto_off: false } }),
  );
  const card = await controls(page);
  await expect(card.getByText('Workshop power', { exact: true })).toBeVisible();
  await expect(card.getByTitle('Auto power-off after print')).toBeEnabled();
  await expect(card.getByTitle('You do not have permission to control smart plugs')).toBeDisabled();
});

test('overlay reports unavailable status and recovers on the next poll', async ({ page }) => {
  await mockFleet(page);
  let available = false;
  await page.route('**/printers/21/status', (route) =>
    available
      ? route.fulfill({ json: { state: 'RUNNING', progress: 35, connected: true } })
      : route.fulfill({ status: 404, json: { detail: 'Missing printer' } }),
  );
  await page.goto('/overlay/21?camera=false&show=progress');
  await expect(page.getByText('Printer unavailable')).toBeVisible();
  available = true;
  await expect(page.getByText('35%')).toBeVisible();
});
