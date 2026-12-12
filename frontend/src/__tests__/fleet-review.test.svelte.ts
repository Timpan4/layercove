vi.mock('../svelte/auth.svelte', () => ({
  auth: { authEnabled: false, loading: false },
  hasPermission: () => true,
}));
import { afterEach, expect, it, vi } from 'vitest';
import { mount, unmount, flushSync, tick, createRawSnippet } from 'svelte';
import { api, type Printer } from '../api/client';
import { queryClient } from '../svelte/pages/fleet/queries.svelte';
import { importStandardPreset } from '../svelte/pages/fleet/PrinterSlicerBindingsData';
import { classifyState } from '../svelte/pages/fleet/CameraTileData';
import Power from '../svelte/pages/fleet/PowerDropdownItem.svelte';
import Dropdown from '../svelte/pages/fleet/ToolbarDropdown.svelte';
import Menu from '../svelte/pages/fleet/ToolbarMenu.svelte';
import Collapsible from '../svelte/pages/fleet/Collapsible.svelte';
import Plot from '../svelte/pages/fleet/HistoryPlot.svelte';
import ProfileLink from '../svelte/pages/fleet/ProfileLink.svelte';
import Copy from '../svelte/pages/fleet/CopyButton.svelte';
import Nozzle from '../svelte/pages/fleet/NozzleTemperatureControlBox.svelte';
import Popover from '../svelte/pages/fleet/IndicatorControlPopover.svelte';
import Edit from '../svelte/pages/fleet/EditPrinterModal.svelte';
import Skip from '../svelte/pages/fleet/SkipObjectsModal.svelte';
import Bindings from '../svelte/pages/fleet/PrinterSlicerBindings.svelte';

const target = document.body;
let component: Record<string, unknown> | undefined;
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.replaceChildren();
  queryClient.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
const printer = { id: 21, name: 'Test', model: 'X1', provider: 'bambu', is_active: true } as Printer;
const button = () => target.querySelector('button')!;
const escape = () =>
  document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
const snippet = createRawSnippet(() => ({ render: () => '<button>Nested</button>' }));
const pending = () => new Promise<never>(() => {});
it('refuses mixed batches before approving even a preceding single-profile batch', async () => {
  vi.spyOn(api, 'syncStandardCatalog').mockResolvedValue({} as never);
  vi.spyOn(api, 'listSlicerCatalogProfiles').mockResolvedValue([
    { profile_id: 1, source: 'standard', profile_type: 'printer', display_name: 'X1' },
  ] as never);
  vi.spyOn(api, 'listSlicerCatalogReviews').mockResolvedValue(
    [[1], [1, 2]].map((ids, id) => ({
      id,
      status: 'pending',
      revisions: ids.map((profile_id) => ({ profile_id })),
    })) as never,
  );
  const approvals: number[] = [];
  vi.spyOn(api, 'reviewSlicerCatalogBatch').mockImplementation(async (id) => {
    approvals.push(id);
    throw Error('unexpected approval');
  });
  await expect(importStandardPreset('X1')).rejects.toThrow(/review/i);
  expect(approvals).toEqual([]);
});
it('keeps literal link markers in a printer model outside the Profiles link', () => {
  component = mount(ProfileLink, {
    target,
    props: {
      i18nKey: 'printerSlicerBindings.importProfile',
      values: { model: '<profiles>custom</profiles>' },
    },
  });
  expect(target.textContent).toContain('<profiles>custom</profiles>');
  expect(target.querySelector('a')?.textContent).toBe('Profiles');
});
it('never offers power on while printer status is unknown', () => {
  vi.spyOn(api, 'getPrinterStatus').mockImplementation(pending);
  vi.spyOn(api, 'getSmartPlugStatus').mockImplementation(pending);
  component = mount(Power, {
    target,
    props: { printer, plug: { id: 3, name: 'plug' }, onPowerOn: vi.fn(), isPowering: false },
  });
  flushSync();
  expect(button()).toBeNull();
});
it('distinguishes failed jobs without alarms from completed jobs', () => {
  expect(classifyState('FAILED', 0)).toBe('error');
  expect(classifyState('FINISH', 0)).toBe('finished');
});
it('shows two isolated readings without bridging a missing sample', () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  component = mount(Plot, {
    target,
    props: {
      points: [200, null, 220].map((value, time) => ({ time, value })),
      hours: 1,
      start: 0,
      end: 2,
      unit: 'C',
      label: 'Temp',
      color: 'red',
      axisColor: 'black',
      timeFormat: 'system',
    },
  });
  expect(target.querySelectorAll('polyline')).toHaveLength(0);
  expect(target.querySelectorAll('circle')).toHaveLength(2);
});
it('does not toggle the disclosure on nested button keydown', () => {
  component = mount(Collapsible, { target, props: { summary: snippet, children: snippet } });
  button().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  flushSync();
  expect(target.querySelector('[aria-expanded]')).toHaveAttribute('aria-expanded', 'false');
});
it('restores focus on dropdown escape and selection', () => {
  component = mount(Dropdown, {
    target,
    props: { options: [{ label: 'A', value: 'a' }], value: 'a', onChange: vi.fn() },
  });
  for (const select of [false, true]) {
    button().click();
    flushSync();
    const item = target.querySelectorAll('button')[1];
    item.focus();
    if (select) item.click();
    else escape();
    flushSync();
    expect(button()).toHaveFocus();
    expect(button()).toHaveAttribute('aria-expanded', 'false');
  }
});
it('exposes and dismisses a toolbar menu from its contents', () => {
  component = mount(Menu, {
    target,
    props: {
      label: 'Menu',
      icon: createRawSnippet(() => ({ render: () => '<span>M</span>' })),
      children: snippet,
    },
  });
  button().click();
  flushSync();
  expect(button()).toHaveAttribute('aria-expanded', 'true');
  target.querySelectorAll('button')[1].focus();
  escape();
  flushSync();
  expect(button()).toHaveFocus();
  expect(button()).toHaveAttribute('aria-expanded', 'false');
});
it('keeps the copy confirmation for two seconds after the last copy', async () => {
  vi.useFakeTimers();
  vi.stubGlobal('isSecureContext', true);
  vi.stubGlobal('navigator', { clipboard: { writeText: async () => {} } });
  component = mount(Copy, { target, props: { value: 'ABC' } });
  const initial = button().title;
  button().click();
  await tick();
  vi.advanceTimersByTime(1500);
  button().click();
  await tick();
  vi.advanceTimersByTime(600);
  flushSync();
  expect(button().title).not.toBe(initial);
  vi.advanceTimersByTime(1400);
  flushSync();
  expect(button().title).toBe(initial);
});
it('focuses the portal and dismisses on Escape', async () => {
  const onClose = vi.fn();
  component = mount(Popover, {
    target,
    props: { title: 'Set', options: [{ label: 'PLA', value: 210 }], onClose },
  });
  flushSync();
  await tick();
  expect(button()).toHaveFocus();
  escape();
  expect(onClose).toHaveBeenCalledOnce();
});
it.each([
  ['', false],
  ['350', false],
  ['210', true],
] as const)('rejects invalid or pending custom submission %s %s', (value, isPending) => {
  const changes: number[] = [];
  component = mount(Nozzle, {
    target,
    props: { label: 'Left', isActive: true, isPending, onSubmit: (v: number) => changes.push(v) },
  });
  const input = target.querySelector('input')!;
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  target.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  expect(changes).toEqual([]);
});
it('does not save after dismissing during diagnostics', async () => {
  vi.spyOn(api, 'getNetworkSites').mockResolvedValue([]);
  vi.spyOn(api, 'getUsers').mockResolvedValue([] as never);
  const check = Promise.withResolvers<never>();
  vi.spyOn(api, 'diagnoseConnection').mockReturnValue(check.promise);
  const saves: number[] = [];
  vi.spyOn(api, 'updatePrinter').mockImplementation(async (id) => {
    saves.push(id);
    return printer;
  });
  component = mount(Edit, { target, props: { printer, onClose: vi.fn() } });
  flushSync();
  target.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  await unmount(component);
  component = undefined;
  check.resolve({ checks: [] } as never);
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(saves).toEqual([]);
});
it('offers retry on initial object fetch failure', async () => {
  vi.spyOn(api, 'getPrinterStatus').mockImplementation(pending);
  vi.spyOn(api, 'getPrintableObjects').mockRejectedValue(Error('unavailable'));
  component = mount(Skip, { target, props: { printerId: 21, isOpen: true, onClose: vi.fn() } });
  await vi.waitFor(() => expect(target.textContent).toContain('Retry'), { timeout: 1800 });
});
it('keeps custom bindings editable, isolates simultaneous failures and restores saved selections', async () => {
  vi.spyOn(api, 'getPrinterStatus').mockImplementation(pending);
  vi.spyOn(api, 'listSlicerCatalogProfiles').mockResolvedValue([
    { profile_type: 'printer', display_name: 'Custom', compatibility_metadata: {} },
  ] as never);
  vi.spyOn(api, 'listSlicerCatalogBindings').mockResolvedValue(
    [1, 2].map((id) => ({
      id,
      printer_id: 21,
      is_active: true,
      profile_name: 'Custom',
      enforcement_state: 'shadow',
      readiness: { state: 'ready', reason_codes: [] },
    })) as never,
  );
  vi.spyOn(api, 'getSlicerCatalogGroups').mockRejectedValue(Error('classification offline'));
  vi.spyOn(api, 'getSlicerPresets').mockImplementation(pending);
  const requests = [Promise.withResolvers<never>(), Promise.withResolvers<never>()];
  vi.spyOn(api, 'updateSlicerCatalogBinding').mockImplementation((id) => requests[id - 1].promise);
  component = mount(Bindings, { target, props: { printers: [printer] } });
  const rows = () => Array.from(target.querySelectorAll('[data-testid^="binding-"]'));
  await vi.waitFor(() => expect(rows()).toHaveLength(2));
  for (const row of rows()) {
    const select = row.querySelectorAll('select')[2];
    select.value = 'enforced';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await tick();
  }
  expect.soft(rows()[0].querySelector('button')).toBeDisabled();
  requests[0].reject(Error('row one'));
  requests[1].reject(Error('row two'));
  await vi.waitFor(() => expect(rows()[1].textContent).toContain('row two'));
  expect.soft(rows()[0].textContent).toContain('row one');
  expect.soft(rows()[0].querySelectorAll('select')[2]).toHaveValue('shadow');
  expect.soft(target.textContent).toMatch(/choose profile/i);
  await vi.waitFor(() => expect(rows()[0].textContent).toContain('classification offline'), {
    timeout: 1800,
  });
  expect(rows()[0].querySelector('select')).toBeDisabled();
});

import { queryKeys } from '../api/queryKeys';
import AmsName from '../svelte/pages/fleet/AmsNameHoverCard.svelte';
import Tile from '../svelte/pages/fleet/CameraTile.svelte';
import Cover from '../svelte/pages/fleet/CoverImage.svelte';
import Heater from '../svelte/pages/fleet/HeaterHistoryModal.svelte';
import Debug from '../svelte/pages/fleet/MQTTDebugModal.svelte';
vi.mock('../svelte/pages/fleet/live.svelte', () => ({ currentMediaToken: () => null }));
vi.mock('../svelte/pages/fleet/camera.svelte', () => ({
  cameraSessionFor: () => ({ streamUrl: () => '/stream', snapshotUrl: (n: number) => '/frame/' + n }),
}));
it('retries a failed snapshot and clears no signal on load', () => {
  vi.useFakeTimers();
  component = mount(Tile, {
    target,
    props: {
      printerId: 21,
      printerName: 'Test',
      mode: 'snapshot',
      connected: true,
      snapshotIntervalMs: 1000,
    },
  });
  flushSync();
  const first = target.querySelector('img')!;
  first.dispatchEvent(new Event('error'));
  flushSync();
  vi.advanceTimersByTime(1000);
  flushSync();
  const next = target.querySelector('img')!;
  expect(next).toBeTruthy();
  expect(next.src).not.toBe(first.src);
  expect(target.textContent).toMatch(/no signal/i);
  next.dispatchEvent(new Event('load'));
  flushSync();
  expect(target.textContent).not.toMatch(/no signal/i);
});
it('keeps stale image events from enabling a replacement preview and restores focus', async () => {
  const props = $state({ url: '/first' });
  component = mount(Cover, { target, props });
  flushSync();
  const first = target.querySelector('img')!;
  props.url = '/second';
  flushSync();
  first.dispatchEvent(new Event('load'));
  flushSync();
  expect.soft(button()).toBeDisabled();
  target.querySelector('img')!.dispatchEvent(new Event('load'));
  flushSync();
  button().focus();
  button().click();
  flushSync();
  expect(target.querySelector('[role=dialog] button')).toHaveFocus();
  escape();
  flushSync();
  await tick();
  expect(button()).toHaveFocus();
});
it('allows keyboard AMS renaming without overlapping saves', async () => {
  const labels: string[] = [];
  vi.spyOn(api, 'saveAmsLabel').mockImplementation((_printer, _ams, name) => {
    labels.push(name);
    return pending();
  });
  component = mount(AmsName, {
    target,
    props: {
      ams: { id: 1 } as never,
      printerId: 21,
      label: 'AMS',
      canEdit: true,
      onSaved: vi.fn(),
      children: createRawSnippet(() => ({ render: () => '<span>AMS</span>' })),
    },
  });
  expect.soft(button()).toBeTruthy();
  button().focus();
  await vi.waitFor(() => expect(target.querySelector('input')).toBeTruthy());
  const input = target.querySelector('input')!;
  input.focus();
  input.value = 'Studio';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  for (let i = 0; i < 2; i++)
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  expect(labels).toEqual(['Studio']);
});
it('leaves the edit form open when dismissing a nested maintenance confirmation', async () => {
  vi.spyOn(api, 'getNetworkSites').mockResolvedValue([]);
  vi.spyOn(api, 'getUsers').mockResolvedValue([] as never);
  vi.spyOn(api, 'diagnoseConnection').mockResolvedValue({ checks: [] } as never);
  queryClient.setQueryData(queryKeys.printerStatus(21), { state: 'RUNNING' });
  const onClose = vi.fn();
  component = mount(Edit, { target, props: { printer, onClose } });
  flushSync();
  target.querySelector<HTMLInputElement>('#edit_maintenance_mode')!.click();
  target.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  await tick();
  flushSync();
  expect(target.querySelector('[role=dialog]')).toBeTruthy();
  escape();
  flushSync();
  expect(onClose).not.toHaveBeenCalled();
});
it('disables the saved connection check for unsaved URLs', () => {
  vi.spyOn(api, 'getNetworkSites').mockResolvedValue([]);
  vi.spyOn(api, 'getUsers').mockResolvedValue([] as never);
  vi.spyOn(api, 'getSpoolmanInventorySpools').mockResolvedValue([]);
  component = mount(Edit, {
    target,
    props: { printer: { ...printer, provider: 'moonraker' }, onClose: vi.fn() },
  });
  flushSync();
  const input = target.querySelector<HTMLInputElement>('#edit_moonraker_base_url')!;
  input.value = 'http://example.test';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  expect(
    [...target.querySelectorAll('button')].find((b) => /test.*connection/i.test(b.textContent!)),
  ).toBeDisabled();
});
it('drops skip confirmations when closed and when the current job changes', async () => {
  const props = $state({ printerId: 21, isOpen: true, onClose: () => {} });
  vi.spyOn(api, 'getPrinterStatus').mockResolvedValue({
    connected: true,
    layer_num: 5,
    current_print: 'a',
    state: 'RUNNING',
  } as never);
  vi.spyOn(api, 'getPrintableObjects').mockResolvedValue({
    objects: [{ id: 1, name: 'cube' }],
    total: 1,
  } as never);
  component = mount(Skip, { target, props });
  const skip = () => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Skip')!;
  await vi.waitFor(() => expect(skip()).toBeEnabled());
  skip().click();
  flushSync();
  expect(target.querySelectorAll('[role=dialog]')).toHaveLength(2);
  props.isOpen = false;
  flushSync();
  props.isOpen = true;
  flushSync();
  expect.soft(target.querySelectorAll('[role=dialog]')).toHaveLength(1);
  skip().click();
  flushSync();
  queryClient.setQueryData(queryKeys.printerStatus(21), {
    connected: true,
    layer_num: 5,
    current_print: 'b',
    state: 'RUNNING',
  });
  await vi.waitFor(() => expect(target.querySelectorAll('[role=dialog]')).toHaveLength(1));
});
it('names and focuses heater history and plots only real readings', async () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.spyOn(api, 'getSettings').mockResolvedValue({} as never);
  vi.spyOn(api, 'getPrinterSensorHistory').mockResolvedValue({
    series: [
      {
        sensor_kind: 'nozzle',
        data: [1, 2]
          .map((n) => ({ recorded_at: new Date(Date.now() - n * 60000).toISOString(), value: 220 - n * 10 }))
          .reverse(),
      },
    ],
  } as never);
  component = mount(Heater, {
    target,
    props: { printerId: 21, printerName: 'Test', isOpen: true, initialKind: 'nozzle', onClose: vi.fn() },
  });
  await vi.waitFor(() => expect(target.querySelector('polyline')).toBeTruthy());
  const dialog = target.querySelector('[role=dialog]')!;
  expect.soft(dialog).toHaveAccessibleName(/heater/i);
  expect.soft(dialog.contains(document.activeElement)).toBe(true);
  expect(target.querySelector('polyline')!.getAttribute('points')?.split(' ')).toHaveLength(2);
});
it('renders ordinary MQTT string payloads', async () => {
  queryClient.setQueryData(['mqtt-logs', 21], {
    logging_enabled: true,
    logs: [
      { timestamp: new Date().toISOString(), direction: 'in', topic: 'status', payload: 'device ready' },
    ],
  });
  component = mount(Debug, { target, props: { printerId: 21, printerName: 'Test', onClose: vi.fn() } });
  flushSync();
  expect(target.textContent).toContain('device ready');
});
import Viewer from '../svelte/pages/fleet/EmbeddedCameraViewer.svelte';
import CameraPage from '../svelte/pages/CameraPage.svelte';
vi.mock('../svelte/router', async () => ({
  url: (await import('svelte/store')).readable(new URL('http://localhost/camera/21')),
}));
it.each(['viewer', 'page'])(
  'ignores late probes and prevents overlapping requests in the %s',
  async (mode) => {
    vi.useFakeTimers();
    vi.stubGlobal('fetch', vi.fn(pending));
    vi.spyOn(api, 'getPrinter').mockResolvedValue(printer);
    vi.spyOn(api, 'getPrinterStatus').mockImplementation(pending);
    const probe = Promise.withResolvers<never>();
    const calls = vi.spyOn(api, 'getCameraStatus').mockReturnValue(probe.promise);
    component =
      mode === 'viewer'
        ? mount(Viewer, { target, props: { printerId: 21, printerName: 'Test', onClose: vi.fn() } })
        : mount(CameraPage, { target });
    flushSync();
    target.querySelector('img')!.dispatchEvent(new Event('load'));
    flushSync();
    await vi.advanceTimersByTimeAsync(10000);
    expect.soft(calls).toHaveBeenCalledTimes(1);
    target
      .querySelector<HTMLButtonElement>(mode === 'viewer' ? '[title=Minimize]' : '[aria-pressed=false]')!
      .click();
    flushSync();
    await vi.advanceTimersByTimeAsync(200);
    probe.resolve({ stalled: true } as never);
    await tick();
    flushSync();
    if (mode === 'viewer') target.querySelector<HTMLButtonElement>('[title=Expand]')!.click();
    flushSync();
    expect(target.textContent).not.toMatch(/reconnecting/i);
  },
);
import Wall from '../svelte/pages/fleet/CameraWall.svelte';
import EmptySlot from '../svelte/pages/fleet/EmptySlotHoverCard.svelte';
import Backup from '../svelte/pages/fleet/AmsBackupModal.svelte';
import AmsHistory from '../svelte/pages/fleet/AMSHistoryModal.svelte';
import EmptyState from '../svelte/pages/fleet/EmptyState.svelte';
import i18n from '../i18n';
it('reserves the live slot for a sufficiently visible camera', () => {
  vi.stubGlobal('fetch', vi.fn(pending));
  let notify!: (entries: Partial<IntersectionObserverEntry>[]) => void;
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(callback: typeof notify) {
        notify = callback;
      }
      observe() {}
      disconnect() {}
    },
  );
  const printers = [printer, { ...printer, id: 22 }];
  for (const p of printers) queryClient.setQueryData(queryKeys.printerStatus(p.id), { connected: true });
  component = mount(Wall, {
    target,
    props: {
      printers,
      maxLive: 1,
      statusMode: 'off',
      snapshotIntervalSec: 5,
      onTileClick: vi.fn(),
      onChangeMaxLive: vi.fn(),
      onChangeSnapshotIntervalSec: vi.fn(),
      onChangeStatusMode: vi.fn(),
    },
  });
  flushSync();
  notify(
    [...target.querySelectorAll('[data-printer-id]')].map((target, index) => ({
      target,
      isIntersecting: true,
      intersectionRatio: index ? 1 : 0.2,
    })),
  );
  flushSync();
  expect(target.querySelector('[data-printer-id="22"] img')).toHaveAttribute('src', '/stream');
});
it('positions empty slot actions below a trigger near the top edge', async () => {
  component = mount(EmptySlot, { target, props: { children: snippet, onAssignSpool: vi.fn() } });
  button().focus();
  await vi.waitFor(() => expect(target.querySelectorAll('[role=group]')).toHaveLength(2));
  expect(parseFloat(target.querySelectorAll<HTMLElement>('[role=group]')[1].style.top)).toBeGreaterThan(0);
});
it('names the AMS backup switch', () => {
  component = mount(Backup, {
    target,
    props: {
      isOpen: true,
      state: true,
      amsUnits: [],
      amsExtruderMap: undefined,
      isDualNozzle: false,
      canToggle: true,
      pending: false,
      onToggle: vi.fn(),
      onClose: vi.fn(),
    },
  });
  expect(target.querySelector('[role=switch]')).toHaveAccessibleName(/backup/i);
});
it('advances the AMS plot window on a new poll even when readings stay unchanged', () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.spyOn(api, 'getSettings').mockImplementation(pending);
  const now = Date.now();
  const data = {
    data: [2, 1].map((n) => ({
      recorded_at: new Date(now - n * 3600000).toISOString(),
      humidity: 45,
      temperature: 23,
    })),
  };
  const key = ['ams-history', 21, 1, 24];
  queryClient.setQueryData(key, data, { updatedAt: now });
  component = mount(AmsHistory, {
    target,
    props: { printerId: 21, printerName: 'P', amsId: 1, amsLabel: 'A', isOpen: true, onClose: vi.fn() },
  });
  flushSync();
  const points = () => target.querySelector('polyline')!.getAttribute('points');
  const first = points();
  queryClient.setQueryData(key, data, { updatedAt: now + 3600000 });
  flushSync();
  expect(points()).not.toBe(first);
});
it('updates empty fleet text when the locale changes', async () => {
  const language = i18n.language;
  i18n.addResourceBundle('de', 'translation', { printers: { noSearchResults: 'No matches here' } });
  try {
    component = mount(EmptyState, { target, props: { isLoading: false } });
    flushSync();
    await i18n.changeLanguage('de');
    flushSync();
    expect(target.textContent).toContain('No matches here');
  } finally {
    await i18n.changeLanguage(language);
    i18n.removeResourceBundle('de', 'translation');
  }
});
