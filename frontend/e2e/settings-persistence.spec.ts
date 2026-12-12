import type { APIRequestContext } from '@playwright/test';
import { expect, test } from './test';

async function prepareIsolatedServer(request: APIRequestContext) {
  // A fresh install redirects to /setup until first-run setup completes.
  const statusResponse = await request.get('/api/v1/auth/status');
  expect(statusResponse.ok()).toBe(true);
  const status = await statusResponse.json();
  if (status.requires_setup) {
    expect((await request.post('/api/v1/auth/setup', { data: { auth_enabled: false } })).ok()).toBe(true);
  } else {
    expect(status.auth_enabled, 'Use an isolated server with authentication disabled').toBe(false);
  }
}

test('main views render live data in one main landmark', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('response', (response) => {
    if (response.status() >= 500) errors.push(new URL(response.url()).pathname);
  });
  for (const [path, title, endpoint] of [
    ['/', 'Printers', 'printers'],
    ['/files', 'File Manager', 'library/files'],
    ['/archives', 'Archives', 'archives'],
    ['/inventory', 'Spool Inventory', 'inventory/spools'],
    ['/queue', 'Print Queue', 'queue'],
    ['/stats', 'Statistics', 'archives/stats'],
    ['/projects', 'Projects', 'projects'],
    ['/maintenance', 'Maintenance', 'maintenance/overview'],
    ['/profiles', 'Profiles', 'cloud/status'],
  ]) {
    const data = page.waitForResponse((response) =>
      new URL(response.url()).pathname.replace(/\/$/, '') === '/api/v1/' + endpoint,
    );
    await page.goto(path);
    expect((await data).ok(), path).toBe(true);
    await expect(page.getByRole('heading', { name: title, exact: true })).toBeVisible();
    await expect(page.getByRole('main'), path).toHaveCount(1);
    expect(errors).toEqual([]);
  }
});

test('Add Spool keeps the shipped PLA swatches distinct across material variants', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  await page.goto('/inventory');
  await page.getByRole('button', { name: 'Add Spool', exact: true }).first().click();
  const form = page.getByRole('dialog', { name: 'Add Spool' });
  await form.getByLabel(/^Material/).fill('PLA');
  await form.getByRole('button', { name: 'PLA', exact: true }).click();
  for (const variant of ['PLA Basic', 'PLA Tough', 'PLA-CF']) {
    await expect(form.getByTitle(`Black (Bambu Lab — ${variant})`, { exact: true })).toBeVisible();
  }
  await form.getByTitle('Black (Bambu Lab — PLA Tough)', { exact: true }).click();
  await expect(form.getByLabel('Color Name', { exact: true })).toHaveValue('Black');
  await expect(form.getByLabel('Hex Color', { exact: true })).toHaveValue('000000');
  await form.getByRole('button', { name: 'Cancel' }).click();
  await expect(form).toHaveCount(0);
});

test('anonymous settings load without requesting private account data', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  const denied: string[] = [];
  page.on('response', (response) => {
    if ([401, 403].includes(response.status())) denied.push(new URL(response.url()).pathname);
  });
  const preferences = page.waitForResponse((response) =>
    new URL(response.url()).pathname.replace(/\/$/, '') === '/api/v1/settings',
  );
  await page.goto('/settings');
  expect((await preferences).ok()).toBe(true);
  await expect(page.locator('#settings-language')).toBeVisible();
  await page.getByRole('button', { name: 'API Keys', exact: true }).click();
  await expect(page.getByRole('textbox', { name: 'Search endpoints' })).toBeVisible();
  expect(denied).toEqual([]);
});

test('System Details displays the runtime reported by the running service', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  const info = await request.get('/api/v1/system/info');
  expect(info.ok()).toBe(true);
  const { system } = await info.json();
  expect(system.runtime).toBe('Rust');
  await page.goto('/system');
  await expect(page.getByText(system.runtime, { exact: true })).toBeVisible();
  await expect(page.getByText('Python', { exact: true })).toHaveCount(0);
});

test('API Browser loads the running service contract from a settings deep link', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  const contract = page.waitForResponse((response) => new URL(response.url()).pathname === '/openapi.json');
  await page.goto('/settings?tab=apikeys');
  const response = await contract;
  expect(response.headers()['content-type']).toContain('application/json');
  expect((await response.json()).paths['/api/v1/auth/status'].get).toBeDefined();
  await page.getByRole('textbox', { name: 'Search endpoints' }).fill('/api/v1/auth/status');
  await expect(page.getByRole('heading', { name: 'authentication', exact: true })).toBeVisible();
});

test('Swagger UI opens local interactive docs from Settings and executes a read', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  await page.goto('/settings?tab=apikeys');
  const origin = new URL(page.url()).origin;
  await page.context().route(
    (url) => /^https?:$/.test(url.protocol) && url.origin !== origin,
    (route) => route.abort(),
  );
  const popup = page.waitForEvent('popup');
  await page.getByRole('link', { name: 'Swagger UI' }).click();
  const docs = await popup;
  await expect(docs).toHaveTitle('LayerCove - Swagger UI', { timeout: 10000 });
  await expect(docs).toHaveURL(origin + '/docs');
  await docs.getByPlaceholder('Filter by tag').fill('authentication');
  await docs.getByRole('button', { name: 'GET /api/v1/auth/status Get Auth Status' }).click();
  await docs.getByRole('button', { name: 'Try it out' }).click();
  const status = docs.waitForResponse(origin + '/api/v1/auth/status');
  await docs.getByRole('button', { name: 'Execute', exact: true }).click();
  expect((await status).ok()).toBe(true);
  await expect(docs.getByText(/"auth_enabled": false/).first()).toBeVisible();
  await docs.close();
});

// A setting changed in the UI must reach the database and survive a reload.
test('date format change persists across reload', async ({ page, request }) => {
  await prepareIsolatedServer(request);
  const original = (await (await request.get('/api/v1/settings')).json()).date_format ?? 'system';
  const target = original === 'iso' ? 'eu' : 'iso';

  try {
    await page.goto('/settings');
    const dateFormat = page.locator('select').filter({ has: page.locator('option[value="iso"]') });

    const saved = page.waitForResponse(
      (r) => r.url().includes('/api/v1/settings') && ['PUT', 'PATCH'].includes(r.request().method()) && r.ok(),
    );
    await dateFormat.selectOption(target);
    await saved;

    await page.reload();
    await expect(dateFormat).toHaveValue(target);
    expect((await (await request.get('/api/v1/settings')).json()).date_format).toBe(target);
  } finally {
    expect((await request.patch('/api/v1/settings', { data: { date_format: original } })).ok()).toBe(true);
  }
});
