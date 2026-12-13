import { expect, test } from './test';

test.use({ serviceWorkers: 'block' });

test.beforeEach(async ({ page }) => {
  let language = 'en';
  await page.routeWebSocket((url) => url.pathname.startsWith('/api/'), (socket) => socket.close());
  await page.route('**/api/**', (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace(/\/$/, '');
    if (path === '/api/v1/auth/status')
      return route.fulfill({ json: { auth_enabled: false, requires_setup: false } });
    if (path === '/api/v1/settings') {
      if (request.method() === 'PUT') language = request.postDataJSON().language;
      return route.fulfill({ json: { language, currency: 'USD', check_updates: false } });
    }
    if (path === '/api/v1/system/storage-usage')
      return route.fulfill({ json: { categories: [], other_breakdown: [], roots: [] } });
    return route.fulfill({ json: [] });
  });
});

test('settings downloads each new language on first use and reuses loaded translations', async ({ page }) => {
  await page.goto('/settings');
  const picker = page.locator('#settings-language');
  const label = page.locator('label[for="settings-language"]');
  await expect(label).toHaveText('Language');
  await expect(picker.locator('option')).toHaveCount(11);

  const scripts: string[] = [];
  page.on('request', (request) => {
    if (request.resourceType() === 'script') scripts.push(request.url());
  });
  for (const [language, translated] of [
    ['de', 'Sprache'], ['es', 'Idioma'], ['fr', 'Langue'], ['it', 'Lingua'],
    ['ja', '言語'], ['ko', '언어'], ['pt-BR', 'Idioma'], ['tr', 'Dil'],
    ['zh-CN', '语言'], ['zh-TW', '語言'],
  ]) {
    scripts.length = 0;
    await picker.selectOption(language);
    await expect(label).toHaveText(translated);
    await expect(page.locator('html')).toHaveAttribute('lang', language);
    expect(scripts, `Expected a separate download on first switch to ${language}`).toHaveLength(1);
  }
  scripts.length = 0;
  await picker.selectOption('en');
  await expect(label).toHaveText('Language');
  await picker.selectOption('de');
  await expect(label).toHaveText('Sprache');
  expect(scripts).toEqual([]);
  await page.reload();
  await expect(picker).toHaveValue('de');
  await expect(label).toHaveText('Sprache');
});

test('a missing translation download still renders the login form in English', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('bambutrack_language', 'ja'));
  let blocked = false;
  await page.route(/\/(?:assets\/ja-[\w-]+\.js|src\/i18n\/locales\/ja\.ts)$/, (route) => {
    blocked = true;
    return route.abort();
  });
  await page.goto('/login');
  await expect(page.getByRole('button', { name: 'Sign in', exact: true })).toBeVisible();
  expect(blocked).toBe(true);
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
});

test('a first-boot appliance locale applies once and respects later choices', async ({ page }) => {
  await page.route('**/api/v1/system/appliance', (route) => route.fulfill({ json: { locale: 'fr_CA' } }));
  await page.goto('/settings');
  const label = page.locator('label[for="settings-language"]');
  await expect(label).toHaveText('Langue');
  await page.locator('#settings-language').selectOption('it');
  await expect(label).toHaveText('Lingua');
  await page.reload();
  await expect(label).toHaveText('Lingua');
  await expect(page.locator('html')).toHaveAttribute('lang', 'it');
});

test.describe('regional preferences', () => {
  test.use({ locale: 'de-AT' });

  for (const [saved, language, signIn] of [
    ['', 'de', 'Anmelden'],
    ['pt-BR', 'pt-BR', 'Entrar'],
    ['zh-Hant-HK', 'zh-TW', '登入'],
  ]) {
    test(`first login render uses ${saved || 'the browser locale'}`, async ({ page }) => {
      await page.addInitScript((locale) => {
        if (locale) localStorage.setItem('bambutrack_language', locale);
        const observer = new MutationObserver(() => {
          const button = document.querySelector('button[type="submit"]');
          if (!button) return;
          sessionStorage.setItem('firstSignIn', button.textContent.trim());
          observer.disconnect();
        });
        observer.observe(document, { childList: true, subtree: true });
      }, saved);
      await page.goto('/login');
      await expect(page.locator('button[type="submit"]')).toBeVisible();
      expect(await page.evaluate(() => sessionStorage.getItem('firstSignIn'))).toBe(signIn);
      await expect(page.locator('html')).toHaveAttribute('lang', language);
    });
  }
});
