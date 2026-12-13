import type { PerspectiveCamera, Scene, Vector3 } from 'three';
import { test, expect } from './test';

test.use({ serviceWorkers: 'block' });

const gcode = ['G90', 'M82', 'G0 X40 Y50 Z0.28', 'G1 X60 Y50 E1', 'G1 X60 Y70 E2', 'G1 X40 Y70 E3', 'G1 X40 Y50 E4', 'G0 Z10', 'G1 X60 Y50 E5', 'G1 X60 Y70 E6', 'G1 X40 Y70 E7', 'G1 X40 Y50 E8', ''].join('\n');
const secondGcode = ['G90', 'M82', 'G0 X200 Y210 Z0.28', 'G1 X210 Y210 E1', 'G1 X210 Y220 E2', 'G1 X200 Y220 E3', 'G1 X200 Y210 E4', ''].join('\n');

interface ViewerWindow extends Window {
  THREE: typeof import('three');
  myScene?: Scene;
  myCameraControls?: { _camera: PerspectiveCamera; getTarget(): Vector3; dollyTo(distance: number, transition: boolean): void };
  BambuddyPrettyGCode: { loadLibraryFile(id: number): void };
}

async function installViewer(page: import('@playwright/test').Page) {
  await page.route('**/api/**', async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.endsWith('/gcode')) {
      await route.fulfill({ contentType: 'text/plain', body: url.pathname.includes('/78/') ? secondGcode : gcode });
      return;
    }
    const body = url.pathname.endsWith('/auth/status') ? { auth_enabled: false, requires_setup: false }
      : url.pathname.endsWith('/library/files/77') ? { id: 77, filename: 'off-center-cube.gcode' }
      : url.pathname.includes('/plugin/') ? { orbitWhenIdle: false, showMirror: false, showNozzle: false }
      : [];
    await route.fulfill({ json: body });
  });
}

async function isToolpathFramed(frame: import('@playwright/test').Frame, bounds = { x: [40, 60], y: [50, 70], z: [0.28, 10] }) {
  return frame.evaluate((bounds) => {
    const viewer = window as unknown as ViewerWindow;
    const camera = viewer.myCameraControls?._camera;
    const object = viewer.myScene?.getObjectByName('gcode');
    if (!camera || !object?.children.length) return false;
    // Project the fixture's extrusion bounds, not the fat-line base mesh.
    for (const x of bounds.x) {
      for (const y of bounds.y) {
        for (const z of bounds.z) {
          const projected = new viewer.THREE.Vector3(x, y, z).project(camera);
          if (![projected.x, projected.y, projected.z].every(Number.isFinite)
            || Math.abs(projected.x) >= 1 || Math.abs(projected.y) >= 1 || Math.abs(projected.z) >= 1) return false;
        }
      }
    }
    return true;
  }, bounds);
}

for (const width of [1280, 390]) {
  test(`standalone preview fits the off-center toolpath when opened and reset at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await installViewer(page);
    await page.goto('/gcode-viewer/?library_file=77');
    const iframe = page;
    await expect(iframe.getByText('off-center-cube.gcode', { exact: true })).toBeVisible();
    const frame = page.mainFrame();
    await expect.poll(() => isToolpathFramed(frame)).toBe(true);
    await iframe.locator('#mycanvas').dragTo(iframe.locator('#mycanvas'), {
      sourcePosition: { x: 100, y: 100 }, targetPosition: { x: 200, y: 200 },
    });
    await iframe.getByRole('button', { name: 'Reset view', exact: true }).click();
    await expect.poll(() => isToolpathFramed(frame)).toBe(true);
    const target = await frame.evaluate(() => {
      const center = (window as unknown as ViewerWindow).myCameraControls!.getTarget();
      return { x: center.x, y: center.y };
    });
    expect(target).toEqual({ x: 50, y: 60 });
    await frame.evaluate(() => (window as unknown as ViewerWindow).BambuddyPrettyGCode.loadLibraryFile(78));
    await expect.poll(async () => frame.evaluate(() => {
      const center = (window as unknown as ViewerWindow).myCameraControls!.getTarget();
      return { x: center.x, y: center.y };
    })).toEqual({ x: 205, y: 215 });
    await expect.poll(() => isToolpathFramed(frame, { x: [200, 210], y: [210, 220], z: [0.28] })).toBe(true);
  });
}

for (const mode of ['M82', 'M83']) {
  test(`${mode} layers retain both filament colors and hide the upper tool when scrubbed`, async ({ page }) => {
    const lines = [mode, 'G90', ';WIDTH:0.45'];
    if (mode === 'M82') lines.unshift('; filament_colour = #21B3AB;#FD8740');
    for (let layer = 1; layer <= 60; layer++) {
      lines.push(layer <= 30 ? 'T0' : 'T1', ';TYPE:External perimeter',
        `G0 X40 Y50 Z${layer * 0.2}`, ...['X60', 'Y70', 'X40', 'Y50'].map((axis, i) => `G1 ${axis} E${mode === 'M82' ? 4 * layer + i : 0.68}`));
    }
    await installViewer(page);
    await page.route('**/77/gcode*', route => route.fulfill({ contentType: 'text/plain', body: lines.join('\n') }));
    await page.route('**/archives/77/capabilities', route => route.fulfill({ json: { filament_colors: ['#21B3AB', '#FD8740'] } }));
    await page.goto(mode === 'M82' ? '/gcode-viewer/?library_file=77' : '/gcode-viewer/?archive=77');
    await expect(page.locator('.slider-handle')).toHaveText('60');
    const colors = async () => {
      const png = await page.locator('#mycanvas').screenshot();
      return page.evaluate(async data => {
        const img = new Image();
        img.src = 'data:image/png;base64,' + data;
        await img.decode();
        const canvas = document.createElement('canvas');
        canvas.width = img.width;
        canvas.height = img.height;
        const ctx = canvas.getContext('2d')!;
        ctx.drawImage(img, 0, 0);
        const pixels = ctx.getImageData(0, 0, img.width, img.height).data;
        let teal = 0, orange = 0;
        for (let i = 0; i < pixels.length; i += 4) {
          const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
          if (g > r + 40 && b > r + 40) teal++;
          if (r > g + 40 && g > b + 20) orange++;
        }
        return { teal: teal > 2000, orange: orange > 2000 };
      }, png.toString('base64'));
    };
    await expect.poll(colors).toEqual({ teal: true, orange: true });
    const slider = page.locator('#myslider');
    const box = await slider.boundingBox();
    await slider.click({ position: { x: box!.width / 2, y: box!.height * 0.7 } });
    await expect.poll(colors).toEqual({ teal: true, orange: false });
  });
}

function surfaceContrast(page: import('@playwright/test').Page) {
  const canvas = page.locator('#mycanvas');
  return async () => {
    const png = await canvas.screenshot();
    return page.evaluate(async data => {
      const img = new Image();
      img.src = 'data:image/png;base64,' + data;
      await img.decode();
      const ctx = document.createElement('canvas').getContext('2d')!;
      ctx.drawImage(img, 36 - img.width / 2, 18 - img.height / 2);
      const pixels = ctx.getImageData(0, 0, 72, 36).data;
      // Measure green variation in an interior patch of the teal surface.
      let sum = 0, squares = 0;
      for (let i = 1; i < pixels.length; i += 4) {
        sum += pixels[i];
        squares += pixels[i] ** 2;
      }
      const mean = sum / (pixels.length / 4);
      return { mean, deviation: Math.sqrt(squares / (pixels.length / 4) - mean ** 2) };
    }, png.toString('base64'));
  };
}

test('dense top fill looks smooth at a distance and shows individual strands up close', async ({ page }) => {
  const lines = ['G90', 'M83', ';WIDTH:0.45', '; filament_colour = #21B3AB'];
  for (let i = 0; i < 240; i++) {
    lines.push(`G0 X40 Y${40 + i * 0.45} Z0.2`, 'G1 X148 E3.6');
  }
  await page.setViewportSize({ width: 760, height: 560 });
  await installViewer(page);
  await page.route('**/77/gcode*', route => route.fulfill({ contentType: 'text/plain', body: lines.join('\n') }));
  await page.goto('/gcode-viewer/?library_file=77');
  await expect(page.locator('.slider-handle')).toHaveText('1');
  const contrast = surfaceContrast(page);
  const far = await contrast();
  expect(far.mean).toBeGreaterThan(100);
  expect(far.deviation).toBeLessThan(3);
  await page.evaluate(() => {
    const controls = (window as unknown as ViewerWindow).myCameraControls!;
    controls.dollyTo(22, false);
  });
  await expect.poll(async () => (await contrast()).deviation).toBeGreaterThan(8);
});

test('stacked layers form a clean wall at a distance', async ({ page }) => {
  const lines = ['G90', 'M83', ';WIDTH:0.45', '; filament_colour = #21B3AB'];
  for (let i = 1; i <= 350; i++) {
    lines.push(`G0 X40 Y80 Z${i * 0.2}`, 'G1 X148 E3.6');
  }
  await page.setViewportSize({ width: 760, height: 560 });
  await installViewer(page);
  await page.route('**/77/gcode*', route => route.fulfill({ contentType: 'text/plain', body: lines.join('\n') }));
  await page.goto('/gcode-viewer/?library_file=77');
  await expect(page.locator('.slider-handle')).toHaveText('350');
  const contrast = surfaceContrast(page);
  const far = await contrast();
  expect(far.mean).toBeGreaterThan(80);
  expect(far.deviation).toBeLessThan(1.5);
  await page.evaluate(() => {
    const controls = (window as unknown as ViewerWindow).myCameraControls!;
    controls.dollyTo(12, false);
  });
  await expect.poll(async () => (await contrast()).deviation).toBeGreaterThan(3);
});

test('archive renders even if optional capabilities never arrive', async ({ page }) => {
  await installViewer(page);
  await page.route('**/archives/77/capabilities', () => { /* stalled metadata */ });
  await page.goto('/gcode-viewer/?archive=77');
  await expect.poll(() => isToolpathFramed(page.mainFrame())).toBe(true);
});

test('failed file switch clears the part and its shadow and allows recovery', async ({ page }) => {
  await installViewer(page);
  await page.route('**/78/gcode*', route => route.fulfill({ status: 404 }));
  await page.goto('/gcode-viewer/?library_file=77');
  await expect.poll(() => isToolpathFramed(page.mainFrame())).toBe(true);
  await page.evaluate(() => (window as unknown as ViewerWindow).BambuddyPrettyGCode.loadLibraryFile(78));
  await expect.poll(() => page.evaluate(() => {
    const { myScene, THREE } = window as unknown as ViewerWindow;
    const hasShadow = myScene?.children.some(child => child instanceof THREE.Mesh &&
      child.material instanceof THREE.MeshBasicMaterial && child.material.map instanceof THREE.CanvasTexture);
    return myScene?.getObjectByName('gcode')?.children.length === 0 && !hasShadow;
  })).toBe(true);
  await expect(page.getByRole('alert')).toContainText('Unable to load G-code');
  await expect(page.locator('#bb-play-btn')).toBeDisabled();
  await page.evaluate(() => (window as unknown as ViewerWindow).BambuddyPrettyGCode.loadLibraryFile(77));
  await expect.poll(() => isToolpathFramed(page.mainFrame())).toBe(true);
  await expect(page.getByRole('alert')).toBeHidden();
  await expect(page.locator('#bb-play-btn')).toBeEnabled();
});

test.describe('high density canvas', () => {
  test.use({ deviceScaleFactor: 2 });
  test('resize reapplies the supersampling budget', async ({ page }) => {
    await installViewer(page);
    await page.setViewportSize({ width: 800, height: 600 });
    await page.goto('/gcode-viewer/?library_file=77');
    await expect.poll(() => isToolpathFramed(page.mainFrame())).toBe(true);
    await page.setViewportSize({ width: 1920, height: 1080 });
    await expect.poll(() => page.locator('#mycanvas').evaluate((canvas: HTMLCanvasElement) =>
      canvas.width >= 1920 && canvas.width * canvas.height <= 4_000_000)).toBe(true);
  });
});

test('thin mirrored paths reflect the nozzle height across the bed', async ({ page }) => {
  await installViewer(page);
  await page.goto('/gcode-viewer/?library_file=77');
  await expect.poll(() => isToolpathFramed(page.mainFrame())).toBe(true);
  await page.getByTitle('Toggle settings').click();
  for (const setting of ['showMirror', 'fatLines']) {
    const response = page.waitForResponse('**/77/gcode*');
    await page.locator('#mygui li').filter({ hasText: setting }).locator('input[type=checkbox]').click();
    await response;
  }
  await expect.poll(() => page.evaluate(() => {
    const { myScene, THREE } = window as unknown as ViewerWindow;
    const layer = myScene?.getObjectByName('layer#1');
    return layer instanceof THREE.LineSegments ? layer.geometry.getAttribute('position').getZ(2) : null;
  })).toBeCloseTo(-0.28);
});

for (const command of ['G2', 'G3']) {
  test(`${command} full circle with an implicit endpoint spans the entire diameter`, async ({ page }) => {
    await installViewer(page);
    await page.route('**/77/gcode*', route => route.fulfill({
      contentType: 'text/plain', body: `G1 X10 Y10 Z0.2\n${command} I5 J0 E1\n`,
    }));
    await page.goto('/gcode-viewer/?library_file=77');
    await expect.poll(() => isToolpathFramed(page.mainFrame(), { x: [10, 20], y: [5, 15], z: [0.2] })).toBe(true);
    const target = await page.evaluate(() => (window as unknown as ViewerWindow).myCameraControls!.getTarget());
    expect(target.x).toBeCloseTo(15, 1);
    expect(target.y).toBeCloseTo(10, 1);
  });
}

test('a short extrusion fits its full width, caps and height', async ({ page }) => {
  await installViewer(page);
  await page.route('**/77/gcode*', route => route.fulfill({
    contentType: 'text/plain', body: 'G0 Z0.2\nG1 X0.1 E0.01\n',
  }));
  await page.goto('/gcode-viewer/?library_file=77');
  const bead = { x: [-0.12, 0.22], y: [-0.225, 0.225], z: [0, 0.2] };
  await expect.poll(() => isToolpathFramed(page.mainFrame(), bead)).toBe(true);
  await page.getByRole('button', { name: 'Reset view' }).click();
  await expect.poll(() => isToolpathFramed(page.mainFrame(), bead)).toBe(true);
});

test('rounded spiral moves stay together until a full rise or a discrete layer change', async ({ page }) => {
  await installViewer(page);
  const body = [
    ';HEIGHT:0.2', 'G0 Z0.2', 'G1 X10 E1', 'G1 Y10 Z0.201 E2', 'G1 X0 E3',
    'G1 Y0 Z0.4 E4', 'G1 X10 Z0.401 E5', 'G1 Y10 E6', 'G0 Z0.5', 'G1 X0 E7',
  ].join('\n');
  await page.route('**/77/gcode*', route => route.fulfill({ contentType: 'text/plain', body }));
  await page.goto('/gcode-viewer/?library_file=77');
  await expect(page.locator('.slider-handle')).toHaveText('3');
});

for (const [flavor, moves, center] of [
  ['marlin', 'M83\nG1 X10 E1\nG90\nG1 X20 E1', 5],
  ['klipper', 'M82\nG1 X10 E1\nG91\nG1 X10 E1', 10],
] as const) {
  test(`firmware footer selects ${flavor} extrusion rules`, async ({ page }) => {
    await installViewer(page);
    // Split the padded Marlin declaration at the chunk boundary. For Klipper
    // put an entire thumbnail after the firmware setting.
    const footer = flavor === 'marlin'
      ? ';FLAVOR:' + (' '.repeat(1024) + 'Marlin\n;').padEnd(256 * 1024, 'A')
      : '; gcode_flavor = klipper\n' + ('; ' + 'A'.repeat(78) + '\n').repeat(3500);
    await page.route('**/77/gcode*', route => route.fulfill({
      contentType: 'text/plain', body: `G0 Z0.2\n${moves}\n${footer}`,
    }));
    await page.goto('/gcode-viewer/?library_file=77');
    await expect.poll(() => page.evaluate(() =>
      (window as unknown as ViewerWindow).myCameraControls?.getTarget().x)).toBe(center);
  });
}
