import type { Page } from '@playwright/test';
import { test, expect } from './test';

test.use({ serviceWorkers: 'block' });

const photo = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
  'base64',
);

async function openFixture(page: Page, path = '/archives') {
  const unexpected: string[] = [];
  const project = {
    id: 8,
    name: 'Fictional jig',
    status: 'active',
    priority: 'normal',
    tags: null,
    notes: null,
    description: null,
    budget: null,
    url: null,
    children: [],
    created_at: '2026-09-10T12:00:00Z',
    updated_at: '2026-09-10T12:00:00Z',
  };
  const makeArchive = (id: number) => ({
    id,
    filename: 'fixture-' + id + '.gcode.3mf',
    print_name: 'Fixture plate ' + id,
    status: 'completed',
    created_at: '2026-09-10T12:00:00Z',
    file_size: 500,
    file_path: 'fixture.3mf',
    filament_type: 'PLA',
    photos: [] as string[],
    duplicate_count: 0,
    quantity: 1,
    tags: 'jig',
    printer_id: null,
    project_id: null,
  });
  const archives = [makeArchive(1), makeArchive(2)];
  const parts: Array<{ id: number; name: string; quantity_needed: number; unit_price: number }> = [];
  page.on('pageerror', (error) => unexpected.push(error.message));
  await page.routeWebSocket(
    (url) => url.pathname.startsWith('/api/'),
    (socket) => socket.close(),
  );
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const req = route.request();
      const endpoint = new URL(req.url()).pathname.replace(/^\/api\/v1/, '').replace(/\/$/, '');
      if (req.method() === 'GET') {
        if (endpoint === '/archives/1/download') {
          return route.fulfill({
            body: 'fictional archive',
            headers: { 'Content-Disposition': 'attachment; filename="fixture.3mf"' },
          });
        }
        if (endpoint === '/archives/1/photos/photo.png')
          return route.fulfill({ contentType: 'image/png', body: photo });
        const bodies = new Map<string, unknown>([
          ['/auth/status', { auth_enabled: false, requires_setup: false }],
          ['/settings', { currency: 'USD', check_updates: false }],
          ['/inventory/colors/map', { colors: {} }],
          ['/archives', archives],
          ['/archives/1', archives[0]],
          ['/archives/2', archives[1]],
          ['/archives/1/delete-impact', { related_queue_items: 1, currently_printing: 1 }],
          ['/archives/1/runs', { items: [], total: 0 }],
          ['/archives/tags', [{ name: 'jig', count: 2 }]],
          ['/projects', [project]],
          ['/projects/8', project],
          ['/projects/8/bom', parts],
        ]);
        return route.fulfill({ json: bodies.get(endpoint) ?? [] });
      }
      const action = req.method() + ' ' + endpoint;
      if (
        ['POST /auth/ws-token', 'POST /auth/media-token', 'POST /printers/camera/stream-token'].includes(
          action,
        )
      ) {
        return route.fulfill({ json: { token: 'fixture' } });
      }
      if (action === 'POST /archives/1/photos' && req.postDataBuffer()?.includes('photo.png')) {
        archives[0].photos = ['photo.png'];
        return route.fulfill({ json: { filename: 'photo.png', photos: archives[0].photos } });
      }
      if (action === 'POST /archives/upload-bulk' && req.postDataBuffer()?.includes('fixture-3.gcode.3mf')) {
        const archive = makeArchive(3);
        archives.push(archive);
        return route.fulfill({ json: { uploaded: 1, failed: 0, results: [archive], errors: [] } });
      }
      if (action === 'PATCH /archives/1' || action === 'PATCH /archives/2') {
        const archive = archives[action.endsWith('1') ? 0 : 1];
        Object.assign(archive, req.postDataJSON());
        return route.fulfill({ json: archive });
      }
      if (action === 'POST /projects/8/add-archives') {
        const ids: number[] = req.postDataJSON().archive_ids;
        for (const archive of archives.filter((item) => ids.includes(item.id))) {
          Object.assign(archive, { project_id: project.id, project_name: project.name });
        }
        return route.fulfill({ json: { message: 'Assigned' } });
      }
      if (action === 'PATCH /projects/8') {
        Object.assign(project, req.postDataJSON());
        return route.fulfill({ json: project });
      }
      if (action === 'PATCH /projects/8/bom/10') {
        const changes = req.postDataJSON();
        Object.assign(parts[0], changes, {
          is_complete: changes.quantity_acquired === parts[0].quantity_needed,
        });
        return route.fulfill({ json: parts[0] });
      }
      if (action === 'POST /projects/8/bom') {
        parts.push({ id: 10, ...req.postDataJSON() });
        return route.fulfill({ json: parts[0] });
      }
      if (action === 'DELETE /projects/8/bom/10') {
        parts.length = 0;
        return route.fulfill({ json: { status: 'ok' } });
      }
      unexpected.push(action);
      return route.fulfill({ status: 405, json: { detail: 'Unexpected fixture write' } });
    },
  );
  await page.goto(path);
  return unexpected;
}

test('editing, attaching a photo, downloading and cancelling a blocked deletion', async ({ page }) => {
  const unexpected = await openFixture(page);
  const card = page.locator('[data-archive-id="1"]');
  await card.getByTitle('Edit', { exact: true }).click();
  const edit = page.getByRole('dialog', { name: 'Edit Archive' });
  await edit.getByLabel('Name', { exact: true }).fill('Finished jig');
  await edit.getByLabel('Tags', { exact: true }).fill('jig, finished');
  await edit
    .getByLabel('Photos of Printed Result')
    .setInputFiles({ name: 'photo.png', mimeType: 'image/png', buffer: photo });
  await expect(edit.getByAltText('Print result')).toBeVisible();
  await edit.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(card.getByRole('heading', { name: 'Finished jig' })).toBeVisible();
  await expect(card.getByText('finished', { exact: true })).toBeVisible();
  await card.getByTitle('View 1 photo').click();
  await expect(page.getByRole('dialog').getByAltText('Photo 1')).toBeVisible();
  await page.keyboard.press('Escape');
  const download = page.waitForEvent('download');
  await card.getByTitle('Download', { exact: true }).click();
  expect((await download).suggestedFilename()).toBe('fixture.3mf');
  await card.getByTitle('Delete', { exact: true }).click();
  const confirm = page.getByRole('dialog');
  await expect(confirm.getByRole('button', { name: /^Delete/ })).toBeDisabled();
  await confirm.getByRole('button', { name: 'Cancel' }).click();
  await expect(card).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('bulk tagging updates each selected archive and leaves existing tags intact', async ({ page }) => {
  const unexpected = await openFixture(page);
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('button', { name: 'Select All' }).click();
  await page.getByRole('button', { name: 'Tags', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Add Tags' });
  const input = dialog.getByPlaceholder('Enter new tag...');
  await input.fill('verified');
  await input.press('Enter');
  await dialog.getByRole('button', { name: 'Add Tags', exact: true }).last().click();
  for (const id of [1, 2]) {
    const card = page.locator('[data-archive-id="' + id + '"]');
    await expect(card.getByText('jig', { exact: true })).toBeVisible();
    await expect(card.getByText('verified', { exact: true })).toBeVisible();
  }
  expect(unexpected).toEqual([]);
});

test('upload shortcut accepts a 3MF and refreshes the archive grid', async ({ page }) => {
  const unexpected = await openFixture(page);
  await expect(page.getByRole('heading', { name: 'Fixture plate 1' })).toBeVisible();
  await page.keyboard.press('u');
  const dialog = page.getByRole('dialog', { name: 'Upload 3MF Files' });
  await dialog.locator('input[type=file]').setInputFiles({
    name: 'fixture-3.gcode.3mf',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('fixture'),
  });
  await dialog.getByRole('button', { name: 'Upload (1)' }).click();
  await expect(dialog.getByText('1 uploaded')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('heading', { name: 'Fixture plate 3' })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('adding and editing a project part puts the keyboard in the name field', async ({ page }) => {
  const unexpected = await openFixture(page, '/projects/8');
  await page.getByRole('button', { name: 'Add Part' }).press('Enter');
  const form = page.locator('form');
  const name = form.getByPlaceholder(/Part name/);
  await expect.soft(name).toBeFocused();
  await name.fill('M4 nut');
  await form.getByRole('button', { name: 'Add Part' }).press('Enter');
  await page.getByTitle('Edit', { exact: true }).press('Enter');
  await expect(name).toHaveValue('M4 nut');
  await expect.soft(name).toBeFocused();
  await page.keyboard.press('End');
  await page.keyboard.type(' (brass)');
  await form.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('button', { name: 'M4 nut (brass)', exact: true })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('BOM updates the displayed price and removes a part only on confirmation', async ({ page }) => {
  const unexpected = await openFixture(page, '/projects/8');
  await page.getByRole('button', { name: 'Add Part' }).click();
  const form = page.locator('form');
  await form.getByPlaceholder(/Part name/).fill('M4 nut');
  await form.getByLabel('Qty').fill('3');
  await form.getByLabel('Price ($)').fill('0.50');
  await form.getByRole('button', { name: 'Add Part' }).click();
  await expect(page.getByText('$1.50', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'M4 nut', exact: true }).click();
  await page.getByRole('button', { name: 'Hide done' }).click();
  await expect(page.getByText(/M4 nut/)).toHaveCount(0);
  await page.getByRole('button', { name: 'Show all', exact: true }).click();
  await page.getByTitle('Delete', { exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByText(/M4 nut/)).toBeVisible();
  await page.getByTitle('Delete', { exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click();
  await expect(page.getByText(/No parts in the bill/)).toBeVisible();
  expect(unexpected).toEqual([]);
});
test('assigning an archive to a project affects only that selection', async ({ page }) => {
  const unexpected = await openFixture(page);
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.locator('[data-archive-id="1"]').click();
  await page.getByRole('button', { name: 'Project', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Assign to Project' });
  await dialog.getByRole('button', { name: /Fictional jig/ }).click();
  await expect(page.locator('[data-archive-id="1"]').getByText('Fictional jig')).toBeVisible();
  await expect(page.locator('[data-archive-id="2"]').getByText('Fictional jig')).toHaveCount(0);
  expect(unexpected).toEqual([]);
});

test('project name and formatted notes survive saving and reopening', async ({ page }) => {
  const unexpected = await openFixture(page, '/projects/8');
  await page.getByRole('main').getByRole('button', { name: 'Edit', exact: true }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Edit Project' });
  await dialog.getByLabel('Name', { exact: true }).fill('Revised jig');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Revised jig' })).toBeVisible();
  const notes = page.getByRole('heading', { name: 'Notes', exact: true }).locator('..');
  await notes.getByRole('button', { name: 'Edit' }).click();
  await page.locator('[contenteditable=true]').fill('Use matte finish');
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+b');
  await notes.getByRole('button', { name: 'Save' }).click();
  await expect(page.locator('main strong').filter({ hasText: 'Use matte finish' })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Revised jig' })).toBeVisible();
  await expect(page.locator('main strong').filter({ hasText: 'Use matte finish' })).toBeVisible();
  expect(unexpected).toEqual([]);
});
