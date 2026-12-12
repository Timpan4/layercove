import type { Page } from '@playwright/test';
import { expect, test } from './test';

test.use({ serviceWorkers: 'block' });

const spool = {
  id: 82,
  material: 'PLA',
  subtype: 'Basic',
  color_name: 'Ocean blue',
  brand: 'TestCo',
  rgba: '336699FF',
  label_weight: 1000,
  core_weight: 200,
  weight_used: 150,
  archived_at: null,
  created_at: '2026-10-01T00:00:00Z',
  updated_at: '2026-10-01T00:00:00Z',
  slicer_filament: 'GFA00',
  slicer_filament_name: 'TestCo PLA Basic',
  note: 'For the blue enclosure',
  tag_uid: null,
  tray_uuid: null,
};

async function fixture(page: Page, spoolman = false) {
  const calls: { path: string; body: unknown }[] = [];
  const devices = [
    {
      device_id: 'test-device',
      online: true,
      nfc_reader_type: 'Demo reader',
      display_brightness: 80,
      display_blank_timeout: 120,
      tare_offset: 0,
      calibration_factor: 3.75,
    },
  ];
  const spools = [spool];
  await page.routeWebSocket(
    () => true,
    (socket) => socket.close(),
  );
  await page.route(
    (url) => url.pathname.startsWith('/api/v1/'),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname.slice('/api/v1'.length).replace(/\/$/, '');
      if (path === '/auth/status')
        return route.fulfill({ json: { auth_enabled: false, requires_setup: false } });
      if (path === '/auth/ws-token' || path === '/printers/camera/stream-token') {
        return route.fulfill({ json: { token: 'fixture' } });
      }
      if (request.method() !== 'GET') {
        const body: unknown = request.postData() ? request.postDataJSON() : null;
        calls.push({ path, body });
        if (path === '/inventory/spools/82' && request.method() === 'PATCH') {
          if (typeof body === 'object' && body && 'note' in body && typeof body.note === 'string') {
            spools[0] = { ...spools[0], note: body.note };
          }
          return route.fulfill({ json: spools[0] });
        }
        if (path === '/inventory/spools/82/k-profiles' && request.method() === 'PUT') {
          return route.fulfill({ json: [] });
        }
        if (path === '/inventory/spools/bulk') {
          const created = [83, 84].map((id) => ({ ...spool, id, material: 'PETG', weight_used: 0 }));
          spools.push(...created);
          return route.fulfill({ json: created });
        }
        if (path.endsWith('/labels')) {
          return route.fulfill({ status: 422, json: { detail: 'Fixture label error' } });
        }
        return route.fulfill({ status: 405, json: { detail: 'Read-only fixture' } });
      }
      const responses = new Map<string, unknown>([
        ['/settings', { language: 'en', currency: 'USD', low_stock_threshold: 20 }],
        [
          '/settings/spoolman',
          { spoolman_enabled: String(spoolman), spoolman_url: spoolman ? 'http://fixture.invalid' : '' },
        ],
        ['/inventory/spools', spoolman ? [] : spools],
        ['/spoolman/inventory/spools', spoolman ? spools : []],
        ['/inventory/spools/82', spool],
        [
          '/inventory/spools/82/usage',
          [
            {
              id: 1,
              print_name: 'Enclosure lid',
              weight_used: 37.5,
              percent_used: 4,
              status: 'completed',
              created_at: spool.created_at,
            },
          ],
        ],
        ['/local-presets', { filament: [], printer: [], process: [] }],
        ['/spoolbuddy/devices', devices],
      ]);
      return route.fulfill({ json: responses.get(path) ?? [] });
    },
  );
  return calls;
}

test('Add Spool lets users choose different color names with the same hex value', async ({ page }) => {
  await fixture(page);
  await page.goto('/inventory');
  await page.getByRole('button', { name: 'Add Spool', exact: true }).first().click();
  const form = page.getByRole('dialog', { name: 'Add Spool' });
  await form.getByRole('button', { name: 'Show all', exact: true }).click();
  for (const name of ['Pink', 'Hot Pink']) {
    await form.getByRole('button', { name, exact: true }).click({ timeout: 5000 });
    await expect(form.getByLabel('Color Name', { exact: true })).toHaveValue(name);
    await expect(form.getByLabel('Hex Color', { exact: true })).toHaveValue('FF69B4');
  }
});

test('Quick Add preference survives reopening and bulk creation refreshes inventory', async ({ page }) => {
  const calls = await fixture(page);
  await page.goto('/inventory');
  const open = page.getByRole('button', { name: 'Add Spool', exact: true }).first();
  const dialog = page.getByRole('dialog', { name: 'Add Spool', exact: true });
  const quick = dialog.getByRole('switch', { name: 'Quick Add (Stock)' });
  await open.click();
  await expect(quick).toBeChecked();
  await quick.click();
  await page.keyboard.press('Escape');
  await open.click();
  await expect(quick).not.toBeChecked();
  await quick.click();
  await dialog.getByLabel(/^Material/).fill('PETG');
  await dialog.getByRole('button', { name: 'PETG', exact: true }).click();
  await dialog.getByLabel('Quantity', { exact: true }).fill('2');
  await dialog.getByRole('button', { name: 'Add Spool', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole('cell', { name: 'PETG', exact: true })).toHaveCount(2);
  expect(calls).toEqual([
    {
      path: '/inventory/spools/bulk',
      body: expect.objectContaining({
        quantity: 2,
        spool: expect.objectContaining({ material: 'PETG' }),
      }),
    },
  ]);
});

test('A direct spool link opens its editor and usage history, then clears the URL', async ({ page }) => {
  const calls = await fixture(page);
  await page.goto('/inventory?spool=82');
  const dialog = page.getByRole('dialog', { name: 'Edit Spool #82' });
  await expect(dialog.getByText('Enclosure lid')).toBeVisible();
  await expect(dialog.getByText('37.5g')).toBeVisible();
  await expect(page).toHaveURL(/\/inventory$/);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(calls).toEqual([]);
});

for (const spoolman of [false, true]) {
  test(`Label selection and print errors in ${spoolman ? 'Spoolman' : 'local'} inventory`, async ({
    page,
  }) => {
    const calls = await fixture(page, spoolman);
    await page.goto('/inventory');
    await page.getByRole('button', { name: 'Print label for this spool', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: /Print spool labels/ });
    await dialog.getByText(/Monochrome \(/).click();
    await dialog.getByRole('button', { name: /Box label \(40/ }).click();
    await expect(page.getByText(/Fixture label error/)).toBeVisible();
    await expect(dialog).toBeVisible();
    expect(calls).toEqual([
      {
        path: spoolman ? '/spoolman/labels' : '/inventory/labels',
        body: { spool_ids: [82], monochrome: true, template: 'box_40x30' },
      },
    ]);
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
  });
}

test('SpoolBuddy browses stock, opens tag drafts and reads the connected scale without device writes', async ({
  page,
}) => {
  const calls = await fixture(page);
  await page.goto('/spoolbuddy/inventory');
  const main = page.getByRole('main');
  await main.getByRole('button', { name: /Ocean blue/ }).click();
  await expect(main.getByText('For the blue enclosure')).toBeVisible();
  await page.goto('/spoolbuddy/write-tag');
  await expect(main.getByRole('button', { name: /TestCo PLA/ })).toBeVisible();
  await expect(main.getByText(/Select a spool, then place/)).toBeVisible();
  await main.getByRole('button', { name: 'New Spool', exact: true }).click();
  await expect(main.getByLabel('Material', { exact: true })).toBeVisible();
  await main.getByRole('button', { name: 'Full', exact: true }).click();
  await expect(main.getByLabel(/^Slicer Preset/)).toBeVisible();
  await page.goto('/spoolbuddy/ams');
  await expect(main.getByText('No printer selected')).toBeVisible();
  await page.goto('/spoolbuddy/settings');
  await expect(main.getByText('Demo reader')).toBeVisible();
  await main.getByRole('button', { name: 'Display', exact: true }).click();
  await expect(main.getByRole('slider')).toHaveValue('80');
  await page.goto('/spoolbuddy/calibration');
  await expect(main.getByText('3.75', { exact: true })).toBeVisible();
  await main.getByRole('button', { name: 'Calibrate', exact: true }).click();
  await expect(main.getByText(/Remove all items/)).toBeVisible();
  expect(calls).toEqual([]);
});
test('An open inventory card picks up a late color catalog response', async ({ page }) => {
  const calls = await fixture(page);
  let release!: () => void;
  const ready = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(
    (url) => url.pathname.endsWith('/inventory/colors/map'),
    async (route) => {
      await ready;
      return route.fulfill({ json: { colors: { '336699': 'Catalog marine' } } });
    },
  );
  await page.route(
    (url) => url.pathname.endsWith('/inventory/spools'),
    (route) => route.fulfill({ json: [{ ...spool, color_name: null }] }),
  );
  try {
    await page.goto('/inventory');
    await page.getByRole('button', { name: 'Cards', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'PLA Basic' })).toBeVisible();
    await expect(page.getByText('Catalog marine')).toHaveCount(0);
  } finally {
    release();
  }
  await expect(page.getByText('Catalog marine')).toBeVisible();
  expect(calls).toEqual([]);
});

test('A scan opens the AMS picker before the spool list catches up', async ({ page }) => {
  const calls = await fixture(page);
  await page.goto('/spoolbuddy');
  const main = page.getByRole('main');
  await expect(main.getByText('Current Spool', { exact: true })).toBeVisible();
  await page.evaluate(() => {
    window.dispatchEvent(
      new CustomEvent('spoolbuddy-weight', {
        detail: {
          device_id: 'test-device',
          data: { weight_grams: 785, stable: true, raw_adc: 222 },
        },
      }),
    );
    window.dispatchEvent(
      new CustomEvent('spoolbuddy-tag-matched', {
        detail: {
          device_id: 'test-device',
          tag_uid: 'FFBBAA11',
          spool: {
            id: 108,
            material: 'ABS',
            color_name: 'Scan violet',
            label_weight: 1000,
            weight_used: 415,
            core_weight: 200,
          },
        },
      }),
    );
  });
  await expect(main.getByText('Scan violet', { exact: true })).toBeVisible();
  await main.getByRole('button', { name: 'Assign to AMS' }).click();
  const heading = main.getByRole('heading', { name: /Assign to AMS.*Scan violet.*#108/ });
  await expect(heading).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(heading).toHaveCount(0);
  expect(calls).toEqual([]);
});
test('The AMS slot picker offers an inventory assignment without sending a command', async ({ page }) => {
  const calls = await fixture(page);
  const printer = { id: 54, name: 'Fictional workstation', model: 'P1S' };
  const status = {
    connected: true,
    ams: [
      {
        id: 0,
        humidity: 35,
        temp: 26,
        tray: [{ id: 0, tray_type: 'PLA', tray_color: '336699FF', remain: 85 }],
      },
    ],
  };
  await page.route(
    (url) => /^\/api\/v1\/printers(?:\/54(?:\/status)?)?\/?$/.test(url.pathname),
    (route) => {
      const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
      if (route.request().method() !== 'GET') return route.fallback();
      return route.fulfill({
        json: path.endsWith('/status') ? status : path.endsWith('/54') ? printer : [printer],
      });
    },
  );
  await page.goto('/spoolbuddy/ams');
  const main = page.getByRole('main');
  await main.getByTitle('AMS Slot 1', { exact: true }).click();
  await main.getByRole('button', { name: /Assign Spool/ }).click();
  const assign = main.getByRole('button', { name: 'Assign Spool', exact: true });
  await expect(assign).toBeDisabled();
  await main.getByRole('button', { name: /TestCo PLA/ }).click();
  await expect(assign).toBeEnabled();
  await main.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(assign).toHaveCount(0);
  expect(calls).toEqual([]);
});

test('Forecast changes its projection window and opens a shopping list draft', async ({ page }) => {
  const calls = await fixture(page);
  await page.route(
    (url) => url.pathname.endsWith('/inventory/spools'),
    (route) => route.fulfill({ json: [{ ...spool, created_at: '2020-01-01T00:00:00Z' }] }),
  );
  await page.goto('/inventory');
  await page.getByRole('button', { name: 'Forecast', exact: true }).click();
  const chart = page.getByRole('img', { name: /Projected Stock/ });
  await expect(chart).toBeVisible();
  const points = chart.locator('polyline');
  await expect(points).toHaveCount(1);
  await expect(points).toHaveAttribute('points', /^(?:\S+ ){30}\S+$/);
  await page.getByRole('button', { name: '1W', exact: true }).click();
  await expect(points).toHaveAttribute('points', /^(?:\S+ ){7}\S+$/);
  await page
    .getByRole('button', { name: /Add to (shopping list|cart)/i })
    .first()
    .click();
  await expect(page.getByRole('heading', { name: 'Add to Shopping List' })).toBeVisible();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  expect(calls).toEqual([]);
});
test('Editing a note preserves tracked usage and location when those fields are untouched', async ({
  page,
}) => {
  const calls = await fixture(page);
  await page.goto('/inventory');
  await page.getByRole('table').getByRole('button', { name: 'Edit', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit Spool #82' });
  const note = dialog.getByLabel('Note', { exact: true });
  await expect(note).toHaveValue(spool.note);
  await note.fill('Saved from the spool editor');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  expect(calls).toHaveLength(2);
  expect(calls).toContainEqual({ path: '/inventory/spools/82/k-profiles', body: [] });
  const patch = calls.find((call) => call.path === '/inventory/spools/82');
  expect(patch).toMatchObject({
    path: '/inventory/spools/82',
    body: { note: 'Saved from the spool editor' },
  });
  expect(patch?.body).not.toHaveProperty('weight_used');
  expect(patch?.body).not.toHaveProperty('location_id');
  await page.getByRole('table').getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(note).toHaveValue('Saved from the spool editor');
});
test('The filament settings tab filters spool weights and colors independently', async ({ page }) => {
  const calls = await fixture(page);
  await page.route(
    (url) => url.pathname.endsWith('/inventory/catalog'),
    (route) =>
      route.fulfill({
        json: [
          { id: 55, name: 'Workshop core', weight: 185, is_default: false },
          { id: 56, name: 'Refill core', weight: 225, is_default: false },
        ],
      }),
  );
  await page.route(
    (url) => url.pathname.endsWith('/inventory/colors'),
    (route) =>
      route.fulfill({
        json: [
          { id: 71, manufacturer: 'TestCo', color_name: 'Ocean blue', hex_color: '#336699', material: 'PLA' },
          {
            id: 72,
            manufacturer: 'Other',
            color_name: 'Forest green',
            hex_color: '#336633',
            material: 'PETG',
          },
        ],
      }),
  );
  await page.goto('/settings?tab=filament');
  await expect(page.getByRole('cell', { name: 'Workshop core' })).toBeVisible();
  await expect(page.getByRole('cell', { name: 'Ocean blue' })).toBeVisible();
  await page.getByPlaceholder('Search catalog...', { exact: true }).fill('Refill');
  await expect(page.getByRole('cell', { name: 'Workshop core' })).toHaveCount(0);
  await expect(page.getByRole('cell', { name: 'Refill core' })).toBeVisible();
  await page.getByPlaceholder('Search colors...', { exact: true }).fill('Forest');
  await expect(page.getByRole('cell', { name: 'Ocean blue' })).toHaveCount(0);
  await expect(page.getByRole('cell', { name: 'Forest green' })).toBeVisible();
  expect(calls).toEqual([]);
});
