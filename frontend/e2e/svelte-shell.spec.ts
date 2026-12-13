import type { Page } from '@playwright/test';
import { expect, test } from './test';

test.use({ serviceWorkers: 'block' });

async function fixture(page: Page, initial: 'setup' | 'anonymous' | 'signed-in' = 'anonymous', canTrash = false) {
  let state = initial;
  const writes: string[] = [];
  const user = {
    id: 42,
    username: 'operator',
    is_active: true,
    is_admin: false,
    permissions: canTrash ? ['library:read_own', 'library:delete_own'] : ['library:read_own'],
    groups: [],
  };
  await page.addInitScript((signedIn) => {
    localStorage.setItem('bambutrack_language', 'en');
    if (signedIn) sessionStorage.setItem('auth_token', 'fictional-session');
  }, initial === 'signed-in');
  await page.routeWebSocket(
    (url) => url.pathname === '/api/v1/ws',
    (socket) => socket.close(),
  );
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname.replace(/\/$/, '');
      if (
        [
          '/api/v1/auth/ws-token',
          '/api/v1/printers/camera/stream-token',
          '/api/v1/auth/media-token',
        ].includes(path)
      ) {
        return route.fulfill({ json: { token: 'fictional-media-token' } });
      }
      if (request.method() !== 'GET') writes.push(path);
      if (path === '/api/v1/auth/status')
        return route.fulfill({
          json: { auth_enabled: state !== 'setup', requires_setup: state === 'setup' },
        });
      if (path === '/api/v1/auth/setup') {
        expect(request.postDataJSON()).toEqual({
          auth_enabled: true,
          admin_username: 'owner',
          admin_password: 'Fictional-Password1',
        });
        state = 'anonymous';
        return route.fulfill({ json: { auth_enabled: true, admin_created: true } });
      }
      if (path === '/api/v1/auth/login') {
        return route.fulfill({
          json: { requires_2fa: true, pre_auth_token: 'first', two_fa_methods: ['totp', 'email'] },
        });
      }
      if (path === '/api/v1/auth/2fa/email/send') {
        expect(request.postDataJSON()).toEqual({ pre_auth_token: 'first' });
        return route.fulfill({ json: { message: 'Verification code sent', pre_auth_token: 'second' } });
      }
      if (path === '/api/v1/auth/2fa/verify') {
        expect(request.postDataJSON()).toEqual({ pre_auth_token: 'second', code: '123456', method: 'email' });
        return route.fulfill({ json: { access_token: 'fictional-session', user } });
      }
      if (path === '/api/v1/auth/me') return route.fulfill({ json: user });
      if (path === '/api/v1/settings') return route.fulfill({ json: { check_updates: false } });
      if (path === '/api/v1/library/stats')
        return route.fulfill({ json: { total_files: 0, total_folders: 0, total_size_bytes: 0 } });
      return route.fulfill({ json: [] });
    },
  );
  return writes;
}

for (const mode of ['light', 'dark']) {
  const asset = mode === 'dark' ? 'light' : 'dark';
  test(`first setup validates credentials and retains the ${mode} wordmark through login`, async ({
    page,
  }) => {
    const writes = await fixture(page, 'setup');
    await page.addInitScript((value) => localStorage.setItem('theme-mode', value), mode);
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'LayerCove Setup' })).toBeVisible();
    const brand = page.getByRole('img', { name: 'LayerCove' });
    await expect(brand).toHaveAttribute('src', `/img/layercove-wordmark-${asset}.svg`);
    await page.getByLabel('Enable Authentication').check();
    await page.getByLabel('Admin Username').fill('owner');
    await page.getByLabel('Admin Password', { exact: false }).fill('Fictional-Password1');
    await page.getByLabel('Confirm Password').fill('does-not-match');
    await page.getByRole('button', { name: 'Complete Setup' }).click();
    await expect(page.getByRole('alert')).toHaveText('Passwords do not match');
    expect(writes).toEqual([]);
    await page.getByLabel('Confirm Password').fill('Fictional-Password1');
    await page.getByRole('button', { name: 'Complete Setup' }).click();
    await expect(page.getByRole('button', { name: 'Sign in', exact: true })).toBeVisible();
    await expect(brand).toHaveAttribute('src', `/img/layercove-wordmark-${asset}.svg`);
    expect(writes).toEqual(['/api/v1/auth/setup']);
  });
}

test('setup rejects incomplete character classes before creating the first account', async ({page})=>{
  const writes = await fixture(page, 'setup');
  await page.goto('/setup');
  await page.getByLabel('Enable Authentication').check();
  await page.getByLabel('Admin Username').fill('owner');
  await page.getByLabel('Admin Password',{exact:false}).fill('onlyletters');
  await page.getByLabel('Confirm Password').fill('onlyletters');
  await page.getByRole('button',{name:'Complete Setup'}).click();
  await expect(page.getByRole('alert')).toContainText('one uppercase',{timeout:1500});
  expect(writes).toEqual([]);
});

test('a saved preview link opens the same file view at the site root', async ({ page }) => {
  const writes = await fixture(page, 'signed-in', true);
  await page.goto('/new/files?folder=7#selection');
  await expect(page).toHaveURL(new URL('/files?folder=7#selection', page.url()).href);
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
  await page.goto('/new');
  await expect(page).toHaveURL(new URL('/', page.url()).href);
  expect(writes).toEqual([]);
});

test('root navigation survives a deep link reload and browser history', async ({ page }) => {
  const writes = await fixture(page, 'signed-in', true);
  await page.goto('/');
  const files = page.getByRole('link', { name: 'File Manager', exact: true });
  await expect(files).toHaveAttribute('href', '/files');
  await files.click();
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
  const trash = page.locator('a[href$="/files/trash"]');
  await page.getByRole('button', { name: 'More', exact: true }).click();
  await expect(trash).toHaveAttribute('href', '/files/trash');
  await trash.click();
  await expect(page).toHaveURL(new URL('/files/trash', page.url()).href);
  await page.reload();
  await expect(page.getByRole('link', { name: 'File Manager', exact: true })).toHaveAttribute(
    'aria-current', 'page',
  );
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
  await page.keyboard.press('1');
  await expect(page).toHaveURL(new URL('/', page.url()).href);
  await expect(page.locator('link[rel="manifest"]')).toHaveCount(1);
  expect(writes).toEqual([]);
});

test('email verification returns to a protected deep link and preserves granular navigation permissions', async ({
  page,
}) => {
  const writes = await fixture(page);
  await page.goto('/files?folder=7#selection');
  await expect(page).toHaveURL(new URL('/login', page.url()).href);
  await page.getByLabel('Username', { exact: true }).fill('operator');
  await page.getByLabel('Password', { exact: true }).fill('Fictional-Password1');
  await page.getByRole('button', { name: 'Sign in', exact: true }).click();
  await page.getByRole('button', { name: 'Email Code' }).click();
  const field = page.getByLabel('Verification Code', { exact: true });
  await expect(field).toBeDisabled();
  await page.getByRole('button', { name: 'Send Code via Email' }).click();
  await field.fill('123456');
  await page.getByRole('button', { name: 'Verify', exact: true }).click();
  await expect(page).toHaveURL(new URL('/files?folder=7#selection', page.url()).href);
  const sidebar = page.getByRole('complementary');
  await expect(sidebar.getByRole('link', { name: 'File Manager' })).toHaveAttribute('aria-current', 'page');
  await expect(sidebar.getByRole('link', { name: 'Settings' })).toHaveCount(0);
  await expect(sidebar.getByRole('link', { name: 'MakerWorld' })).toHaveCount(0);
  expect(writes).toEqual(['/api/v1/auth/login', '/api/v1/auth/2fa/email/send', '/api/v1/auth/2fa/verify']);
});

test('a collapsed sidebar retains accessible links and switches its compact brand mark', async ({ page }) => {
  await fixture(page, 'signed-in');
  await page.goto('/files');
  await page.getByRole('button', { name: 'Collapse sidebar' }).click();
  const brand = page.getByRole('img', { name: 'LayerCove' });
  await expect(brand).toHaveAttribute('src', '/img/layercove-mark-light.svg');
  await page.getByRole('button', { name: 'Switch to light mode' }).click();
  await expect(brand).toHaveAttribute('src', '/img/layercove-mark-dark.svg');
  await expect(page.getByRole('link', { name: 'Printers', exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Expand sidebar' })).toBeVisible();
  await expect(brand).toHaveAttribute('src', '/img/layercove-mark-dark.svg');
});

test('direct history changes and browser back enforce the protected route permissions', async ({ page }) => {
  await fixture(page, 'signed-in');
  await page.goto('/files');
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
  await page.evaluate(() => history.pushState(null, '', '/settings?tab=users'));
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole('link', { name: 'Printers', exact: true })).toHaveAttribute(
    'aria-current',
    'page',
  );
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
});

test('dispatch progress survives page navigation and clears when the operator signs out', async ({
  page,
}) => {
  await fixture(page, 'signed-in');
  await page.goto('/files');
  await expect(page.getByRole('heading', { name: 'File Manager', exact: true })).toBeVisible();
  await page.evaluate(() => {
    const detail = { queue_item_id: 7, file_name: 'fixture-draft.3mf', printer_name: 'Workshop printer' };
    window.dispatchEvent(
      new CustomEvent('bambuddy:dispatch-toast', {
        detail: { ...detail, type: 'queue_item_uploading', total_bytes: 4096 },
      }),
    );
    window.dispatchEvent(
      new CustomEvent('bambuddy:dispatch-toast', {
        detail: { ...detail, type: 'queue_item_upload_progress', bytes_transferred: 2048, pct: 50 },
      }),
    );
  });
  const toast = page.getByTestId('dispatch-toast-wrapper');
  await expect(toast).toContainText('fixture-draft.3mf');
  await expect(toast).toContainText('50.0%');
  await page.getByRole('link', { name: 'Printers', exact: true }).click();
  await expect(page).toHaveURL(/\/$/);
  await expect(toast).toContainText('Workshop printer');
  await page.getByRole('button', { name: 'Logout', exact: true }).click();
  await expect(page.getByLabel('Password', { exact: true })).toBeVisible();
  await expect(toast).toHaveCount(0);
});

test('kiosk search uses the touch keyboard and restores navigation when dismissed', async ({ page }) => {
  const writes = await fixture(page, 'signed-in');
  await page.goto('/spoolbuddy/inventory');
  const search = page.getByRole('main').getByRole('textbox');
  const dashboard = page.getByRole('link', { name: 'Dashboard', exact: true });
  await expect(dashboard).toBeVisible();
  await search.click();
  await expect(dashboard).toBeHidden();
  await page.getByText('p', { exact: true }).click();
  await page.getByText('l', { exact: true }).click();
  await page.getByText('a', { exact: true }).click();
  await expect(search).toHaveValue('pla');
  await page.getByText('✕ Close', { exact: true }).click();
  await expect(dashboard).toBeVisible();
  await expect(search).toHaveValue('pla');
  expect(writes).toEqual([]);
});

test('the G-code deep link opens the shell and leaves the trailing-slash URL to the standalone viewer', async ({
  page,
}) => {
  await fixture(page, 'signed-in');
  await page.goto('/gcode-viewer?library_file=77', { waitUntil: 'domcontentloaded' });
  await expect(page.getByRole('link', { name: 'Printers', exact: true })).toBeVisible();
  await expect(page.locator('iframe[title="GCode Viewer"]')).toHaveAttribute(
    'src',
    '/gcode-viewer/?library_file=77',
  );
});
