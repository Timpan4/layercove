import { expect, test } from './test';
import JSZip from 'jszip';
import type { Page, Route } from '@playwright/test';

test.use({ serviceWorkers: 'block', locale: 'en-US' });

const file = {
  id: 71,
  filename: 'bracket.gcode.3mf',
  file_type: 'gcode.3mf',
  file_size: 128,
  print_count: 0,
  duplicate_count: 0,
  created_at: '2026-10-01T00:00:00Z',
  tags: [],
};
const folder = { id: 24, name: 'Workshop', file_count: 1, children: [], is_external: false };
const tag = { id: 13, name: 'Reusable', file_count: 0 };
const defaults = new Map<string, unknown>([
  ['/auth/status', { auth_enabled: false, requires_setup: false }],
  ['/settings', { check_updates: false, use_slicer_api: false }],
  ['/library/folders', [folder]],
  [
    '/library/folders/24/readme',
    { filename: 'README.md', content: '# Fixture instructions', truncated: false },
  ],
  ['/library/tags', [tag]],
  ['/library/files', [file]],
  ['/library/trash', { total: 0, items: [] }],
  ['/makerworld/status', { has_cloud_token: true, can_download: true }],
]);

async function fixture(
  page: Page,
  handle: (route: Route, path: string, url: URL) => Promise<void> | undefined,
) {
  const unexpected: string[] = [];
  await page.routeWebSocket(/.*/, (socket) => socket.close());
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    async (route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.replace(/^\/api\/v1/, '').replace(/\/$/, '');
      if (path === '/auth/ws-token' || path === '/printers/camera/stream-token') {
        return route.fulfill({ json: { token: 'fixture' } });
      }
      const response = handle(route, path, url);
      if (response) return response;
      if (request.method() === 'GET') return route.fulfill({ json: defaults.get(path) ?? [] });
      unexpected.push(request.method() + ' ' + path);
      return route.fulfill({ status: 405, json: { detail: 'Unexpected write' } });
    },
  );
  return unexpected;
}

test('the first of two grid cards opens Quick slice above its toolbar and backdrop at 1280px', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 844 });
  const unexpected = await fixture(page, (route, path) => {
    if (path === '/settings') return route.fulfill({ json: { check_updates: false, use_slicer_api: true } });
    if (path === '/slicer/capabilities')
      return route.fulfill({ json: { capabilities: { process_schema: true } } });
    if (path === '/library/files')
      return route.fulfill({
        json: [1, 2].map((id) => ({ ...file, id, filename: 'cube-' + id + '.stl', file_type: 'stl' })),
      });
  });
  await page.goto('/files');
  await page.getByRole('button', { name: 'Actions: cube-1.stl', exact: true }).click();
  await page.getByRole('button', { name: 'Quick slice', exact: true }).click({ timeout: 3000 });
  await expect(page.getByRole('heading', { name: 'Slice model', exact: true })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('library selection follows a renamed, tagged and moved file and downloads its real name', async ({
  page,
}) => {
  let name = file.filename;
  let tagged = false;
  let moved = false;
  const unexpected = await fixture(page, (route, path, url) => {
    const request = route.request();
    if (path === '/library/files/71' && request.method() === 'PUT') {
      name = request.postDataJSON().filename;
      return route.fulfill({ json: { ...file, filename: name } });
    }
    if (path === '/library/files') {
      const inFolder = url.searchParams.get('folder_id') === '24';
      return route.fulfill({
        json: inFolder !== moved ? [] : [{ ...file, filename: name, tags: tagged ? [tag] : [] }],
      });
    }
    if (path === '/library/tags/bulk-assign') {
      const body = request.postDataJSON();
      tagged = body.file_ids[0] === 71 && body.tag_ids[0] === 13 && body.action === 'add';
      return route.fulfill({ json: { files_updated: 1, associations_added: 1 } });
    }
    if (path === '/library/files/move') {
      const body = request.postDataJSON();
      moved = body.folder_id === 24 && body.file_ids[0] === 71;
      return route.fulfill({ json: { moved: 1 } });
    }
    if (path === '/library/files/71/download') {
      return route.fulfill({
        body: 'sample',
        headers: { 'Content-Disposition': 'attachment; filename="' + name + '"' },
      });
    }
  });
  await page.goto('/files');
  const main = page.getByRole('main');
  const dialog = page.getByRole('dialog');
  const button = (name: string) => main.getByRole('button', { name, exact: true });
  await main.getByRole('checkbox', { name: file.filename }).check();
  await button('Actions: ' + file.filename).click();
  await button('Rename').click();
  await expect(dialog.getByRole('textbox')).toHaveValue('bracket');
  await dialog.getByRole('textbox').fill('hinge');
  await dialog.getByRole('button', { name: 'Rename' }).click();
  await expect(main.getByRole('checkbox', { name: 'hinge.gcode.3mf' })).toBeChecked();
  await button('Tag').click();
  await dialog.getByRole('checkbox', { name: /Reusable/ }).check();
  await dialog.getByRole('button', { name: 'Add tags' }).click();
  await expect(main.getByRole('button', { name: tag.name, exact: true })).toHaveCount(2);
  await button('Move').click();
  await dialog.getByRole('button', { name: folder.name }).click();
  await dialog.getByRole('button', { name: 'Move', exact: true }).click();
  await expect(main.getByRole('heading', { name: 'hinge.gcode.3mf' })).toHaveCount(0);
  await button(folder.name).click();
  await expect(main.getByRole('heading', { name: 'Fixture instructions' })).toBeVisible();
  await button('Actions: hinge.gcode.3mf').click();
  const download = page.waitForEvent('download');
  await button('Download').click();
  expect((await download).suggestedFilename()).toBe('hinge.gcode.3mf');
  expect(unexpected).toEqual([]);
});

test('folder upload retains failed files and shows successful files after dismissal', async ({ page }) => {
  let uploaded = false;
  const unexpected = await fixture(page, (route, path, url) => {
    if (path !== '/library/files') return;
    if (route.request().method() === 'POST') {
      if (route.request().postDataBuffer()?.includes('rejected.stl'))
        return route.fulfill({ status: 422, json: { detail: 'Invalid STL geometry' } });
      uploaded =
        url.searchParams.get('folder_id') === '24' &&
        url.searchParams.get('generate_stl_thumbnails') === 'true';
      return route.fulfill({ json: { id: 72, filename: 'accepted.stl' } });
    }
    return route.fulfill({
      json: uploaded ? [{ ...file, id: 72, filename: 'accepted.stl', file_type: 'stl' }] : [],
    });
  });
  await page.goto('/files?folder=24');
  await page.getByRole('button', { name: 'Upload', exact: true }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Upload Files' });
  await dialog.locator('input[type=file]').setInputFiles(
    ['accepted.stl', 'rejected.stl'].map((name) => ({
      name,
      mimeType: 'model/stl',
      buffer: Buffer.from('solid fixture'),
    })),
  );
  await dialog.getByRole('button', { name: 'Upload (2)' }).click();
  await expect(dialog.getByText('Invalid STL geometry')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('checkbox', { name: 'accepted.stl' })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('trash retention preserves purge settings and restore returns a file to the library', async ({
  page,
}) => {
  const settings = {
    retention_days: 30,
    auto_purge_enabled: true,
    auto_purge_days: 45,
    auto_purge_include_never_printed: false,
  };
  let saved: unknown;
  let restored = false;
  const unexpected = await fixture(page, (route, path) => {
    if (path === '/library/trash/settings') {
      if (route.request().method() === 'PUT') saved = route.request().postDataJSON();
      return route.fulfill({ json: saved ?? settings });
    }
    if (path === '/library/trash/71/restore') {
      restored = true;
      return route.fulfill({ json: { id: 71 } });
    }
    if (path === '/library/files') return route.fulfill({ json: restored ? [file] : [] });
    if (path === '/library/trash')
      return route.fulfill({
        json: {
          retention_days: 30,
          total: restored ? 0 : 1,
          items: restored
            ? []
            : [{ ...file, deleted_at: '2026-10-03T00:00:00Z', auto_purge_at: '2026-11-02T00:00:00Z' }],
        },
      });
  });
  await page.goto('/files/trash');
  await page.getByLabel('Auto-delete after').fill('12');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect.poll(() => saved).toEqual({ ...settings, retention_days: 12 });
  await page.getByRole('button', { name: 'Delete now' }).click();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Restore', exact: true }).click();
  await expect(page.getByText('The trash is empty.')).toBeVisible();
  await page.getByRole('link', { name: 'Back to File Manager' }).click();
  await expect(page.getByRole('checkbox', { name: file.filename })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('MakerWorld import opens the chosen folder and changing URL drops the resolved design', async ({
  page,
}) => {
  let imported = false;
  const unexpected = await fixture(page, (route, path) => {
    if (path === '/makerworld/resolve')
      return route.fulfill({
        json: {
          model_id: 19,
          design: { title: 'Desk spacer' },
          already_imported_library_ids: [],
          instances: [{ id: 98, profileId: 79, title: 'Single plate' }],
        },
      });
    if (path === '/makerworld/import') {
      const body = route.request().postDataJSON();
      imported =
        body.folder_id === 24 && body.instance_id === 98 && body.model_id === 19 && body.profile_id === 79;
      return route.fulfill({
        json: { profile_id: 79, library_file_id: 71, filename: 'spacer.3mf', folder_id: body.folder_id },
      });
    }
    if (path === '/library/files')
      return route.fulfill({ json: imported ? [{ ...file, filename: 'spacer.3mf', file_type: '3mf' }] : [] });
  });
  await page.goto('/makerworld');
  const field = page.getByLabel('MakerWorld URL', { exact: true });
  await field.fill('https://makerworld.com/en/models/19');
  await field.press('Enter');
  await expect(page.getByText('Single plate', { exact: true })).toBeVisible();
  await field.fill('https://makerworld.com/en/models/20');
  await expect(page.getByText('Single plate', { exact: true })).toHaveCount(0);
  await field.fill('https://makerworld.com/en/models/19');
  await field.press('Enter');
  await page.getByLabel('Import to file manager').selectOption({ label: 'Workshop' });
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await page.getByRole('button', { name: 'View in File Manager' }).click();
  await expect(page).toHaveURL(/\/files\?folder=24$/);
  await expect(page.getByRole('checkbox', { name: 'spacer.3mf' })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('completed toolpaths open the standalone G-code adapter inside the shell and return to Files', async ({
  page,
}) => {
  const unexpected = await fixture(page, () => undefined);
  await page.goto('/files');
  await page.getByRole('button', { name: 'Actions: ' + file.filename }).click();
  await page.getByRole('button', { name: '3D Preview' }).click();
  await expect(page.locator('iframe[title="GCode Viewer"]')).toHaveAttribute(
    'src',
    '/gcode-viewer/?library_file=71',
  );
  await page.getByRole('button', { name: 'Back to File Manager' }).click();
  await expect(page.getByRole('checkbox', { name: file.filename })).toBeVisible();
  expect(unexpected).toEqual([]);
});

test('multi-plate 3MF preview loads geometry, switches plate, then shows the G-code layers', async ({
  page,
}) => {
  const zip = new JSZip();
  zip.file(
    '3D/3dmodel.model',
    `<?xml version="1.0"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources><object id="1" type="model"><mesh>
    <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
    <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
  </mesh></object></resources>
  <build><item objectid="1" plate_id="1"/><item objectid="1" plate_id="2" transform="1 0 0 0 1 0 0 0 1 10 0 0"/></build>
</model>`,
  );
  const model = await zip.generateAsync({ type: 'nodebuffer' });
  const unexpected = await fixture(page, (route, path) => {
    if (path === '/library/files')
      return route.fulfill({ json: [{ ...file, filename: 'plates.3mf', file_type: '3mf' }] });
    if (path === '/library/files/71/download')
      return route.fulfill({ body: model, contentType: 'model/3mf' });
    if (path === '/library/files/71/plates')
      return route.fulfill({
        json: {
          is_multi_plate: true,
          plates: [1, 2].map((index) => ({ index, objects: ['bracket'], filaments: [] })),
        },
      });
    if (path === '/library/files/71/gcode')
      return route.fulfill({
        body: 'G90\nM82\nG1 Z0.28\nG1 X10 Y10 E0\nG1 X20 Y10 E1\nG1 X20 Y20 E2\nG0 Z0.48\nG1 X10 Y20 E3\n',
        contentType: 'text/plain',
      });
  });
  await page.goto('/files');
  const menu = page.getByRole('button', { name: 'Actions: plates.3mf' });
  await menu.click();
  await page.getByRole('button', { name: '3D Preview' }).click();
  const dialog = page.getByRole('dialog', { name: 'plates.3mf' });
  await expect(dialog.getByRole('button', { name: 'Zoom in' })).toBeVisible();
  await dialog.getByRole('button', { name: /Plate 2/ }).click();
  await expect(dialog.getByText('Plate 2: 1 object', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'G-code Preview' }).click();
  await expect(dialog.getByRole('slider')).toHaveAttribute('max', '2');
  await dialog.getByRole('slider').press('ArrowLeft');
  await expect(dialog.getByRole('slider')).toHaveValue('1');
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();
  expect(unexpected).toEqual([]);
});

test('nested external folders, recursive search and tag filters choose the right library scope on a phone', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const external = {
    id: 25,
    name: 'Linked',
    file_count: 1,
    children: [],
    is_external: true,
    external_readonly: true,
    external_path: '/fixture/designs',
  };
  const unexpected = await fixture(page, (route, path, url) => {
    if (path === '/library/folders') return route.fulfill({ json: [{ ...folder, children: [external] }] });
    if (path !== '/library/files') return;
    const params = url.searchParams;
    let filename = 'wrong-scope.3mf';
    if (params.get('tag_ids') === '13') filename = 'tagged.3mf';
    else if (params.has('external_only')) filename = 'linked.3mf';
    else if (params.has('internal_only') && params.get('include_root') === 'false') filename = 'managed.3mf';
    else if (params.get('folder_id') === '24')
      filename = params.get('recursive') === 'true' ? 'nested.3mf' : 'direct.3mf';
    return route.fulfill({ json: [{ ...file, filename, file_type: '3mf' }] });
  });
  await page.goto('/files');
  const scope = page.getByRole('combobox', { name: 'Folders', exact: true });
  await expect(page.getByRole('checkbox', { name: 'managed.3mf' })).toBeVisible();
  await scope.selectOption({ label: '🔗 External' });
  await expect(page.getByRole('checkbox', { name: 'linked.3mf' })).toBeVisible();
  await scope.selectOption('24');
  await expect(page.getByRole('checkbox', { name: 'direct.3mf' })).toBeVisible();
  const search = page.getByPlaceholder('Search files...');
  await search.fill('nested');
  await expect(page.getByRole('checkbox', { name: 'nested.3mf' })).toBeVisible();
  await search.clear();
  await page.getByRole('button', { name: tag.name }).click();
  await expect(page.getByRole('checkbox', { name: 'tagged.3mf' })).toBeVisible();
  expect(unexpected).toEqual([]);
});

for (const eligible of [true, false]) {
  test(
    'pipeline preserves the file and copy count when eligibility is ' + (eligible ? 'clear' : 'overridden'),
    async ({ page }) => {
      const runs: unknown[] = [];
      const unexpected = await fixture(page, (route, path) => {
        if (path === '/settings')
          return route.fulfill({
            json: { use_slicer_api: true, pipeline_max_copies: 4, check_updates: false },
          });
        if (path === '/library/files')
          return route.fulfill({ json: [{ ...file, filename: 'fixture.stl', file_type: 'stl' }] });
        if (path === '/slicer-pipelines')
          return route.fulfill({
            json: {
              pipelines: [
                { id: 21, name: 'Fixture pipeline', target_kind: 'specific_printer', target_printer_id: 6 },
              ],
            },
          });
        if (path === '/slicer-pipelines/21/check-eligibility')
          return route.fulfill({
            json: { ok: eligible, issues: eligible ? [] : [{ kind: 'printer_offline' }] },
          });
        if (path === '/slicer-pipelines/21/run') {
          runs.push(route.request().postDataJSON());
          return route.fulfill({ json: { id: 99 } });
        }
      });
      await page.goto('/files');
      const menu = page.getByRole('button', { name: 'Actions: fixture.stl' });
      await menu.click();
      await page.getByRole('button', { name: 'Run with pipeline', exact: true }).click();
      const dialog = page.getByRole('dialog', { name: 'Run with pipeline' });
      await dialog.getByRole('spinbutton', { name: 'Copies' }).fill('3');
      await dialog.getByRole('button', { name: /Fixture pipeline/ }).click();
      if (!eligible) {
        await expect(dialog.getByText('Target printer is offline.')).toBeVisible();
        expect(runs).toEqual([]);
        await dialog.getByRole('button', { name: 'Run anyway' }).click();
      }
      await expect(dialog).toHaveCount(0);
      expect(runs).toEqual([{ source_library_file_id: 71, copies: 3, force: !eligible }]);
      await expect(menu).toBeFocused();
      expect(unexpected).toEqual([]);
    },
  );
}
