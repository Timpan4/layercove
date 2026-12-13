import JSZip from 'jszip';
import { test, expect } from './test';
import type { Page } from '@playwright/test';

test.use({ serviceWorkers: 'block', locale: 'en-US' });

async function terminalFleet(page: Page) {
  await page.routeWebSocket(/\/api\//, socket => socket.close());
  await page.route('**/api/**', route => {
    const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
    let json: unknown = [];
    if (path.endsWith('token')) json = { token: 'fixture' };
    if (path.endsWith('/auth/status')) json = { auth_enabled: false, requires_setup: false };
    if (path.endsWith('/inventory/colors/map')) json = { colors: {} };
    if (path.endsWith('/settings')) json = { check_updates: false };
    if (path.endsWith('/printers')) json = [
      { id: 1, name: 'Snapshot Voron', provider: 'moonraker', is_active: true,
        external_camera_enabled: true, external_camera_type: 'snapshot', external_camera_url: null,
        external_camera_snapshot_url: 'http://camera.invalid/still', capabilities: { camera: false } },
      { id: 2, name: 'Studio', provider: 'bambu', is_active: true, capabilities: { camera: true } },
    ];
    if (path.endsWith('/printers/1/cameras')) json = [{
      id: 7, printer_id: 1, name: 'Side', is_primary: true, enabled: true,
      available: true, supported_live: false, snapshot_available: true,
    }];
    if (path.endsWith('/cameras/7/snapshot')) return route.fulfill({
      contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"/>',
    });
    if (/\/printers\/\d+\/status$/.test(path)) json = {
      connected: true, state: path.endsWith('/1/status') ? 'FAILED' : 'FINISH',
      temperatures: {}, ams: [], vt_tray: [], hms_errors: [],
    };
    return route.fulfill({ json });
  });
  await page.goto('/');
  await expect(page.getByRole('article', { name: 'Snapshot Voron' }).getByText('Failed', { exact: true }).first()).toBeVisible();
}

test('snapshot-only Moonraker cameras work with legacy capability flags', async ({ page }) => {
  const liveRequests: string[] = [];
  page.on('request', request => {
    if (/\/stream\?/.test(request.url())) liveRequests.push(request.url());
  });
  await terminalFleet(page);
  const card = page.getByRole('article', { name: 'Snapshot Voron' });
  const button = card.getByRole('button', { name: 'Camera', exact: true });
  await expect(button).toBeEnabled();
  await button.click();
  await expect(card.locator('img[src*="/cameras/7/snapshot"]')).toHaveJSProperty('naturalWidth', 160);
  expect(liveRequests).toEqual([]);
});

test('failed prints have a separate count and filter from completed jobs', async ({ page }) => {
  await terminalFleet(page);
  const finished = page.getByRole('button', { name: /^1 finished$/i });
  const failed = page.getByRole('button', { name: /^1 failed$/i });
  await expect(finished).toBeVisible();
  await failed.click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('article', { name: 'Snapshot Voron' })).toBeVisible();
  await finished.click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('article', { name: 'Studio' })).toBeVisible();
});

for (const width of [1440, 728, 390]) {
  test(`printer overview combines print status and actual heater history at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const commands: string[] = [];
    await page.routeWebSocket(/\/api\//, socket => socket.close());
    await page.route(url => url.pathname.startsWith('/api/'), route => {
      const request = route.request();
      const path = new URL(request.url()).pathname.replace(/\/$/, '');
      const id = Number(path.match(/\/(\d+)(?:\/status)?$/)?.[1]);
      let json: unknown = [];
      if (request.method() !== 'GET' && !path.endsWith('token')) {
        commands.push(path);
        return route.fulfill({ json: { success: true } });
      }
      if (path.endsWith('token')) json = { token: 'fixture' };
      if (path.endsWith('/auth/status')) json = { auth_enabled: false, requires_setup: false };
      if (path.endsWith('/inventory/colors/map')) json = { colors: {} };
      if (path.endsWith('/settings')) json = { check_updates: false };
      if (path.endsWith('/printers')) json = ['Voron 2.4', 'Bambu Lab P1S', 'Prusa MINI+'].map((name, i) => ({
        id: i + 1, name, model: name, provider: i === 1 ? 'bambu' : 'moonraker', is_active: true,
        location: 'Studio', capabilities: { camera: false, pause: true, resume: true },
      }));
      if (path.endsWith('/status') && id) json = {
        connected: true, state: id === 2 ? 'PAUSE' : 'RUNNING', progress: 68, remaining_time: 72,
        subtask_name: ['Spiral vase', 'Planetary gear', 'Honeycomb tray'][id - 1], layer_num: 272, total_layers: 400,
        temperatures: { nozzle: 215, nozzle_target: 215, bed: 59, bed_target: 60, chamber: 32 },
        tray_now: 254, vt_tray: [{ id: 254, tray_color: 'FF7700FF', tray_type: 'PLA', remain: 42 }], ams: [],
      };
      if (path.includes('/printer-sensor-history/')) json = {
        printer_id: id, series: ['nozzle', 'bed'].map(sensor_kind => ({
          sensor_kind, data: [25, 12, 6, 1].map(minutes => ({
            recorded_at: new Date(Date.now() - minutes * 60000).toISOString(),
            value: (sensor_kind === 'bed' ? 60 : 215) + minutes / 10,
          })),
        })),
      };
      if (path.endsWith('/queue')) json = [{ id: 3, printer_id: 1, status: 'pending', position: 1, archive_name: 'Twist planter' }];
      return route.fulfill({ json });
    });
    await page.goto('/');
    const voron = page.getByRole('article', { name: 'Voron 2.4' });
    await expect(voron.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '68', { timeout: 10000 });
    await expect(voron.getByText('Spiral vase')).toBeVisible();
    await expect(voron.getByText('42% left')).toBeVisible();
    await expect(page.getByText('On hold')).toBeVisible();
    await page.getByRole('button', { name: 'Search printers' }).click();
    await page.getByRole('searchbox').fill('voron');
    await expect(page.getByRole('article')).toHaveCount(1);
    await page.getByRole('button', { name: 'Search printers' }).click();
    await expect(page.getByRole('article')).toHaveCount(3);
    const history = page.getByRole('combobox', { name: 'Temperature history' });
    await expect(history).toHaveValue('15');
    const graphs = voron.getByRole('slider');
    await expect(graphs).toHaveCount(2);
    await graphs.first().press('Home');
    await expect(graphs.first()).toHaveAttribute('aria-valuetext', /216\.2/);
    await history.selectOption('60');
    await expect(history).toHaveValue('60');
    await graphs.first().press('Home');
    await expect(graphs.first()).toHaveAttribute('aria-valuetext', /217\.5/);
    await history.selectOption('0');
    await expect(graphs).toHaveCount(0);
    await expect(voron.getByText('215°', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Card fields' }).click();
    await page.getByRole('checkbox', { name: 'Bed', exact: true }).uncheck();
    await page.getByRole('button', { name: 'Apply to all' }).click();
    await history.selectOption('15');
    await expect(graphs).toHaveCount(1);
    await expect(page.getByText('Twist planter')).toBeVisible();
    await voron.getByRole('button', { name: 'Pause', exact: true }).click();
    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    expect(commands).toEqual([]);
    await expect(voron.getByRole('button', { name: 'Camera' })).toBeDisabled();
    if (width === 1440) {
      await voron.getByRole('button', { name: 'Pause', exact: true }).click();
      await page.getByRole('button', { name: 'Pause Print', exact: true }).click();
      await expect.poll(() => commands).toEqual(['/api/v1/printers/1/print/pause']);
    }
    await page.reload();
    await expect(graphs).toHaveCount(1);
    expect(await page.locator('main').evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  });
}

test('a job can switch between its 3MF and camera without moving progress or uploading a local preview', async ({ page }) => {
  const zip = new JSZip();
  zip.file('3D/3dmodel.model', `<model><resources><object id="1"><mesh>
    <vertices><vertex x="0" y="0" z="0"/><vertex x="50" y="0" z="0"/>
      <vertex x="0" y="50" z="0"/><vertex x="0" y="0" z="50"/></vertices>
    <triangles><triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/>
      <triangle v1="1" v2="2" v3="3"/><triangle v1="2" v2="0" v3="3"/></triangles>
    </mesh></object></resources><build><item objectid="1"/></build></model>`);
  await page.addInitScript(() => sessionStorage.setItem('auth_token', 'fixture-session'));
  const model = await zip.generateAsync({ type: 'nodebuffer' });
  const commands: string[] = [];
  await page.routeWebSocket(/\/api\//, socket => socket.close());
  await page.route(url => url.pathname.startsWith('/api/'), route => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace(/\/$/, '');
    if (path.endsWith('token')) return route.fulfill({ json: { token: 'fixture' } });
    if (path.includes('/printer-sensor-history/') || (request.method() !== 'GET' && !path.endsWith('/camera/stop'))) commands.push(path);
    if (path.endsWith('/archives/42/download')) return route.fulfill({ body: model });
    if (path.endsWith('/camera/stream')) return route.fulfill({
      contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"/>',
    });
    let json: unknown = [];
    if (path.endsWith('/auth/status')) json = { auth_enabled: true, requires_setup: false };
    if (path.endsWith('/auth/me')) json = { id: 1, username: 'owner', groups: [],
      permissions: ['printers:read', 'camera:view', 'archives:read_own'] };
    if (path.endsWith('/inventory/colors/map')) json = { colors: {} };
    if (path.endsWith('/printers')) json = [{
      id: 1, name: 'Studio', model: 'X1C', provider: 'bambu', is_active: true, capabilities: { camera: true, pause: true },
    }];
    if (path.endsWith('/printers/1/status')) json = {
      connected: true, state: 'RUNNING', progress: 24, current_archive_id: 42, temperatures: { nozzle: 210 }, ams: [], vt_tray: [],
    };
    if (path.endsWith('/archives/42/capabilities')) json = {
      has_model: true, has_source: false, build_volume: { x: 256, y: 256, z: 256 }, filament_colors: ['#ff7722'],
    };
    return route.fulfill({ json });
  });
  await page.goto('/');
  const card = page.getByRole('article', { name: 'Studio' });
  await expect(page.getByRole('combobox', { name: 'Temperature history' })).toHaveCount(0);
  await expect(card.getByRole('button', { name: 'Pause' })).toHaveCount(0);
  const plate = card.locator('canvas');
  await expect(plate).toBeVisible();
  await expect(card.locator('.animate-spin')).toHaveCount(0);
  await expect(card.locator('img')).toHaveCount(0);
  const ring = card.getByRole('progressbar');
  const before = await ring.boundingBox();
  await card.getByRole('button', { name: 'Camera' }).click();
  await expect(card.locator('img[src*="/camera/stream"]')).toHaveJSProperty('naturalWidth', 160);
  expect(await ring.boundingBox()).toEqual(before);
  await card.getByRole('button', { name: 'Model' }).click();
  await expect(plate).toBeVisible();
  await expect(card.locator('img')).toHaveCount(0);
  await page.locator('input[accept=".stl,.3mf"]').setInputFiles({
    name: 'triangle.stl', mimeType: 'model/stl', buffer: Buffer.from(`solid triangle
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 30 0 0
vertex 0 30 0
endloop
endfacet
endsolid triangle`),
  });
  const local = page.getByRole('dialog', { name: 'triangle.stl' });
  await expect(local.locator('canvas')).toBeVisible();
  await expect(local.getByRole('button', { name: /Zoom in/i })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(local).toHaveCount(0);
  expect(commands).toEqual([]);
});
