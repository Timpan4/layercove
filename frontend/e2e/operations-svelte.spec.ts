import { test, expect } from './test';

test.use({ serviceWorkers: 'block' });

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket(
    (url) => url.pathname.startsWith('/api/'),
    (socket) => socket.close(),
  );
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
      if (path.endsWith('/auth/status'))
        return route.fulfill({ json: { auth_enabled: false, requires_setup: false } });
      if (path.endsWith('/settings')) return route.fulfill({ json: { check_updates: false } });
      if (path.endsWith('/auth/ws-token')) return route.fulfill({ json: { token: 'fixture' } });
      if (path.endsWith('/slicer-pipelines'))
        return route.fulfill({
          json: {
            pipelines: [
              { id: 8, name: 'Overnight frames', target_kind: 'printer_class', target_model_class: 'Voron' },
            ],
          },
        });
      return route.fulfill({ status: route.request().method() === 'GET' ? 200 : 405, json: [] });
    },
  );
});

test('mobile queue keeps all four tabs in view when reopening Pipelines', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.route('**/api/v1/pipeline-runs**', (route) =>
    route.fulfill({ json: { runs: [], total: 0 } }),
  );
  await page.goto('/queue?tab=pipelines');
  await expect(page.getByText('No pipeline runs yet.')).toBeVisible();
  await page.goto('/queue');
  await expect(page.getByText('No pipeline runs yet.')).toBeVisible();
  for (const name of ['Pipelines', 'Queue', 'History', 'Timeline']) {
    await expect(page.getByRole('button', { name, exact: true })).toBeInViewport({ ratio: 0.99 });
  }
});

test('pipeline status filters, per-copy errors and clearing terminal runs', async ({ page }) => {
  const run = {
    id: 18,
    pipeline_id: 8,
    copies: 2,
    copies_completed: 1,
    copies_failed: 1,
    copies_cancelled: 0,
    created_at: '2026-10-12T10:00:00Z',
    source_filename: 'frames.3mf',
    status: 'partial_failure',
    target_kind: 'printer_class',
    target_model_class: 'Voron',
    jobs: [
      { id: 91, copy_index: 0, status: 'completed', assigned_printer_name: 'Fixture A' },
      { id: 92, copy_index: 1, status: 'failed', error_message: 'Fixture out of filament' },
    ],
  };
  let cleared = false;
  await page.route('**/api/v1/pipeline-runs**', (route) => {
    const url = new URL(route.request().url());
    if (route.request().method() === 'POST' && url.pathname.endsWith('/clear')) {
      cleared = true;
      return route.fulfill({ json: { deleted: 1 } });
    }
    const status = url.searchParams.get('status');
    const runs = !cleared && (!status || status === run.status) ? [run] : [];
    return route.fulfill({ json: { runs, total: runs.length } });
  });

  await page.goto('/queue?tab=pipelines');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await expect(page.getByText('Overnight frames', { exact: true })).toBeVisible();
  await button('Expand').click();
  await expect(page.getByText('Fixture A', { exact: true })).toBeVisible();
  await expect(page.getByText('Fixture out of filament', { exact: true })).toBeVisible();
  await expect(button('Retry failed')).toBeEnabled();
  await button('Status').press('Enter');
  await expect(page.getByRole('option', { name: 'All statuses' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('option', { name: 'queued', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(button('Status')).toBeFocused();
  await button('Status').click();
  await page.getByRole('option', { name: 'completed', exact: true }).click();
  await expect(page.getByText('No runs match the current filters.')).toBeVisible();
  await button('Clear filters').click();
  await button('Clear log').click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(cleared).toBe(false);
  await button('Clear log').click();
  await page.getByRole('dialog').getByRole('button', { name: 'Clear', exact: true }).click();
  await expect(page.getByText('No pipeline runs yet.')).toBeVisible();
  expect(cleared).toBe(true);
});

test('the queue can be reordered entirely from the keyboard', async ({ page }) => {
  let queue = ['Part alpha', 'Part beta', 'Part gamma'].map((archive_name, index) => ({
    archive_name,
    id: 10 + index,
    position: index + 1,
    status: 'pending',
    printer_id: null,
    created_at: '2026-10-12T10:00:00Z',
  }));
  await page.route('**/api/v1/queue**', (route) => {
    const path = new URL(route.request().url()).pathname.replace(/\/$/, '');
    if (path.endsWith('/reorder') && route.request().method() === 'POST') {
      const { items }: { items: { id: number; position: number }[] } = route.request().postDataJSON();
      queue = queue.map((item) => ({
        ...item,
        position: items.find((update) => update.id === item.id)?.position ?? item.position,
      }));
      return route.fulfill({ json: { message: 'Reordered' } });
    }
    return route.fulfill({ json: path.endsWith('/queue') ? queue : [] });
  });
  await page.goto('/queue');
  const names = page.getByRole('paragraph').filter({ hasText: /Part (alpha|beta|gamma)/ });
  await expect(names).toHaveText(['Part alpha', 'Part beta', 'Part gamma']);
  const first = page.getByRole('button', { name: 'Drag to reorder (ASAP only)' }).first();
  await first.press('Space');
  await first.press('ArrowDown');
  await first.press('Enter');
  await expect(names).toHaveText(['Part beta', 'Part alpha', 'Part gamma']);
});

test('a staged batch only overrides a filament shortage after explicit confirmation', async ({ page }) => {
  const item = {
    id: 81,
    batch_id: 55,
    batch_name: 'Fixture parts',
    archive_name: 'Part D',
    position: 1,
    manual_start: true,
    printer_id: null,
    status: 'pending',
    created_at: '2026-10-12T10:00:00Z',
  };
  const attempts: boolean[] = [];
  await page.route('**/api/v1/queue**', (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname.replace(/\/$/, '');
    if (path.endsWith('/81/start') && route.request().method() === 'POST') {
      const confirmed = url.searchParams.get('skip_filament_check') === 'true';
      attempts.push(confirmed);
      if (!confirmed)
        return route.fulfill({
          status: 409,
          json: {
            detail: {
              code: 'insufficient_filament',
              message: 'Fixture shortage',
              deficit: [{ slot_id: 1, required_grams: 100, remaining_grams: 20 }],
            },
          },
        });
      item.manual_start = false;
      return route.fulfill({ json: item });
    }
    return route.fulfill({ json: path.endsWith('/queue') ? [item] : [] });
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/queue');
  await page.getByTitle('Expand batch').click();
  const start = page.getByTitle('Start Print', { exact: true });
  await start.click();
  const dialog = page.getByRole('dialog', { name: 'Insufficient filament' });
  await expect(dialog).toContainText('Slot 1: needs 100 g, 20 g remaining');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  expect(attempts).toEqual([false]);
  await start.click();
  await dialog.getByRole('button', { name: 'Print Anyway' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('Part D', { exact: true })).toBeVisible();
  await expect(start).toHaveCount(0);
  expect(attempts).toEqual([false, false, true]);
});
