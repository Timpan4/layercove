import type { Page } from '@playwright/test';
import { expect, test } from './test';

test.use({ serviceWorkers: 'block' });

async function account(page: Page, admin = false) {
  const unexpectedWrites: string[] = [];
  await page.addInitScript(() => localStorage.setItem('auth_token', 'fictional-account'));
  await page.routeWebSocket(
    (url) => url.pathname.startsWith('/api/'),
    (socket) => socket.close(),
  );
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname.replace(/\/$/, '');
      if (request.method() !== 'GET') {
        if (
          [
            '/api/v1/auth/ws-token',
            '/api/v1/auth/media-token',
            '/api/v1/printers/camera/stream-token',
          ].includes(path)
        ) {
          return route.fulfill({ json: { token: 'fictional' } });
        }
        unexpectedWrites.push(request.method() + ' ' + path);
        return route.fulfill({ status: 405, json: { detail: 'Read only' } });
      }
      const data = new Map<string, unknown>([
        ['/api/v1/auth/status', { auth_enabled: true, requires_setup: false }],
        [
          '/api/v1/auth/me',
          {
            id: 21,
            username: 'operator',
            email: 'operator@example.invalid',
            groups: [],
            is_admin: admin,
            permissions: ['settings:read', 'camera:view', 'notifications:user_email'],
          },
        ],
        [
          '/api/v1/settings',
          {
            language: 'en',
            date_format: 'system',
            time_format: 'system',
            currency: 'USD',
            user_notifications_enabled: true,
          },
        ],
        ['/api/v1/auth/advanced-auth/status', { advanced_auth_enabled: true }],
        [
          '/api/v1/system/storage-usage',
          {
            categories: [],
            other_breakdown: [],
            roots: [],
            total_bytes: 0,
            total_formatted: '0 B',
            scan_errors: 0,
          },
        ],
      ]);
      return route.fulfill({ json: data.get(path) ?? [] });
    },
  );
  return unexpectedWrites;
}

test('settings search opens the security panel before it has ever been visited', async ({ page }) => {
  const writes = await account(page, true);
  await page.route('**/api/v1/**/encryption-status', (route) =>
    route.fulfill({
      json: {
        key_configured: false,
        key_source: 'none',
        decryption_broken: false,
        legacy_plaintext_rows: { oidc_providers: 0, user_totp: 0 },
        encrypted_rows: { oidc_providers: 0, user_totp: 0 },
      },
    }),
  );
  await page.goto('/settings');
  await page.getByRole('textbox', { name: 'Search settings' }).fill('fernet');
  await page.getByRole('button', { name: /MFA Encryption Status/ }).click();
  await expect(page.getByTestId('encryption-status-card')).toBeVisible();
  await expect(page).toHaveURL(/settings\?tab=users/);
  expect(writes).toEqual([]);
});

test('read-only date changes show the permission error and keep the original value', async ({ page }) => {
  const writes = await account(page);
  await page.goto('/settings');
  const date = page.locator('#settings-date-format');
  await expect(date).toHaveValue('system');
  await date.selectOption('iso');
  await expect(page.getByText('You do not have permission to change settings')).toBeVisible();
  await expect(date).toHaveValue('system');
  expect(writes).toEqual([]);
});

test('an edit during a pending save survives its older response and a reload', async ({ page }) => {
  const writes = await account(page, true);
  let settings = { language: 'en', date_format: 'system', time_format: 'system', currency: 'USD' };
  let release!: () => void;
  const firstSave = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/v1/settings/', async (route) => {
    if (route.request().method() === 'PUT') {
      const patch = route.request().postDataJSON();
      if (patch.date_format === 'iso') await firstSave;
      settings = { ...settings, ...patch };
    }
    await route.fulfill({ json: settings });
  });
  await page.goto('/settings');
  const date = page.locator('#settings-date-format');
  const pending = page.waitForRequest(
    (request) => request.method() === 'PUT' && request.url().endsWith('/settings/'),
  );
  await date.selectOption('iso');
  await pending;
  await date.selectOption('eu');
  release();
  await expect.poll(() => settings.date_format).toBe('eu');
  await expect(date).toHaveValue('eu');
  await page.reload();
  await expect(date).toHaveValue('eu');
  expect(writes).toEqual([]);
});

test('a late Git backup response keeps the newer branch draft', async ({ page }) => {
  const writes = await account(page, true);
  let backup = {
    id: 8,
    provider: 'github',
    repository_url: 'https://backup.example.invalid/test/fixture',
    branch: 'main',
    has_token: true,
    schedule_enabled: false,
    schedule_type: 'daily',
    enabled: true,
    backup_settings: true,
    backup_spools: false,
    backup_archives: false,
    backup_kprofiles: false,
    backup_cloud_profiles: false,
    allow_insecure_http: false,
  };
  let release!: () => void;
  const firstSave = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/v1/github-backup/config', async (route) => {
    if (route.request().method() === 'PATCH') {
      const patch = route.request().postDataJSON();
      if (patch.branch === 'nightly') await firstSave;
      backup = { ...backup, ...patch };
    }
    await route.fulfill({ json: backup });
  });
  await page.goto('/settings?tab=backup');
  const branch = page.getByRole('textbox', { name: 'Branch', exact: true });
  await expect(branch).toHaveValue('main');
  const pending = page.waitForRequest(
    (request) => request.method() === 'PATCH' && request.url().endsWith('/github-backup/config'),
  );
  await branch.fill('nightly');
  await pending;
  await branch.fill('nightly-v2');
  release();
  await expect.poll(() => backup.branch).toBe('nightly-v2');
  await page.reload();
  await expect(branch).toHaveValue('nightly-v2');
  expect(writes).toEqual([]);
});

test('the workflow copy limit is saved even when it is the only change', async ({ page }) => {
  const writes = await account(page, true);
  let settings = {
    language: 'en',
    date_format: 'system',
    time_format: 'system',
    currency: 'USD',
    pipeline_max_copies: 50,
  };
  await page.route('**/api/v1/settings/', (route) => {
    if (route.request().method() === 'PUT') settings = { ...settings, ...route.request().postDataJSON() };
    return route.fulfill({ json: settings });
  });
  await page.goto('/settings?tab=queue');
  const copies = page.getByRole('spinbutton', { name: 'Max copies per run' });
  await expect(copies).toHaveValue('50');
  await copies.fill('27');
  await expect.poll(() => settings.pipeline_max_copies).toBe(27);
  await page.reload();
  await expect(copies).toHaveValue('27');
  expect(writes).toEqual([]);
});

test('a pipeline deep link allows renaming a bundle without losing its target', async ({ page }) => {
  const writes = await account(page, true);
  const preset = { source: 'local', id: 'fixture' };
  let pipeline = {
    id: 33,
    name: 'Fictional PLA',
    description: null,
    target_kind: 'specific_printer',
    target_printer_id: 17,
    target_model_class: null,
    fanout_strategy: 'round_robin',
    printer_preset: preset,
    process_preset: preset,
    filament_presets: [preset],
  };
  await page.route(/\/api\/v1\/printers\/?$/, (route) =>
    route.fulfill({ json: [{ id: 17, model: 'Fixture', name: 'Fictional target' }] }),
  );
  await page.route('**/api/v1/slicer-pipelines/', (route) =>
    route.fulfill({ json: { pipelines: [pipeline] } }),
  );
  await page.route('**/api/v1/slicer-pipelines/33', (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    pipeline = { ...pipeline, ...route.request().postDataJSON() };
    return route.fulfill({ json: pipeline });
  });
  await page.goto('/settings?tab=queue&sub=pipelines');
  await expect(page.getByRole('heading', { name: 'Fictional PLA' })).toBeVisible();
  await page.getByRole('button', { name: 'Rename', exact: true }).click();
  await page.getByRole('textbox', { name: 'Pipeline name' }).fill('Revised PLA');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Revised PLA' })).toBeVisible();
  expect(pipeline.target_printer_id).toBe(17);
  expect(pipeline.fanout_strategy).toBe('round_robin');
  expect(writes).toEqual([]);
});

test('an embedded external link loads in the named sandboxed frame', async ({ page }) => {
  const writes = await account(page);
  await page.route('**/api/v1/external-links/93', (route) =>
    route.fulfill({
      json: { id: 93, name: 'Fictional status', url: 'https://widget.example.invalid/' },
    }),
  );
  await page.route('https://widget.example.invalid/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<h1>Fixture content</h1>' }),
  );
  await page.goto('/external/93');
  const frame = page.getByTitle('Fictional status');
  await expect(frame).toHaveAttribute('sandbox', /allow-forms/);
  await expect(frame.contentFrame().getByRole('heading', { name: 'Fixture content' })).toBeVisible();
  expect(writes).toEqual([]);
});

test('a camera viewer can revoke their own token without seeing API keys or other accounts', async ({
  page,
}) => {
  const writes = await account(page);
  let revoked = false;
  await page.route('**/api/v1/auth/tokens', (route) =>
    route.fulfill({
      json: revoked
        ? []
        : [
            {
              id: 37,
              name: 'Fictional dashboard',
              user_id: 21,
              lookup_prefix: 'example',
              created_at: '2026-01-01T10:00:00Z',
              last_used_at: null,
              expires_at: '2030-01-01T10:00:00Z',
            },
          ],
    }),
  );
  await page.route('**/api/v1/auth/tokens/37', (route) => {
    if (route.request().method() !== 'DELETE') return route.fallback();
    revoked = true;
    return route.fulfill({ status: 204 });
  });
  await page.goto('/settings?tab=apikeys');
  const row = page.getByRole('row').filter({ hasText: 'Fictional dashboard' });
  await expect(row).toBeVisible();
  await expect(page.locator('#card-createapi')).toHaveCount(0);
  await expect(page.getByText('All users (admin view)')).toHaveCount(0);
  await row.getByRole('button', { name: 'Revoke' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
  await expect(row).toBeVisible();
  expect(revoked).toBe(false);
  await row.getByRole('button', { name: 'Revoke' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Revoke' }).click();
  await expect(page.getByText('No tokens yet.')).toBeVisible();
  expect(revoked).toBe(true);
  expect(writes).toEqual([]);
});

test('keyboard changes to personal email notifications persist independently of global settings', async ({
  page,
}) => {
  const writes = await account(page);
  let preferences = {
    notify_print_start: false,
    notify_print_complete: true,
    notify_print_failed: true,
    notify_print_stopped: false,
  };
  await page.route('**/api/v1/user-notifications/preferences', (route) => {
    if (route.request().method() === 'PUT') preferences = route.request().postDataJSON();
    return route.fulfill({ json: preferences });
  });
  await page.goto('/notifications');
  const start = page.getByRole('switch', { name: 'Print Job Starts' });
  await expect(start).not.toBeChecked();
  await start.press('Space');
  await expect(start).toBeChecked();
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Notification preferences saved.')).toBeVisible();
  await page.reload();
  await expect(start).toBeChecked();
  await expect(page.getByRole('switch', { name: 'Print Job Stops' })).not.toBeChecked();
  expect(writes).toEqual([]);
});
