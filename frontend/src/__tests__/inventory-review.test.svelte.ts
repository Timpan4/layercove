import { afterEach, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount, tick } from 'svelte';
import { api, spoolbuddyApi } from '../api/client';
import { queryClient } from '../svelte/pages/inventory/query.svelte';
import { loadColumnConfig, loadSortState } from '../svelte/pages/inventory/InventoryPageTypes';
import { computeHistoryRate } from '../svelte/pages/inventory/ForecastPanelTypes';
import AddToCart from '../svelte/pages/inventory/AddToCartModal.svelte';
import AmsUnit from '../svelte/pages/inventory/AmsUnitCard.svelte';
import FilterPill from '../svelte/pages/inventory/FilterPill.svelte';
import Card from '../svelte/pages/inventory/Card.svelte';
import Pagination from '../svelte/pages/inventory/PaginationBar.svelte';
import Setting from '../svelte/pages/inventory/SettingField.svelte';
import Search from '../svelte/pages/inventory/SearchableSelect.svelte';
import Confirm from '../svelte/pages/inventory/ConfirmModal.svelte';
import WeightPicker from '../svelte/pages/inventory/SpoolWeightPicker.svelte';
import Scale from '../svelte/pages/inventory/ScaleTab.svelte';
import Calibration from '../svelte/pages/inventory/ScaleCalibration.svelte';
import Display from '../svelte/pages/inventory/DisplayTab.svelte';
import History from '../svelte/pages/inventory/SpoolUsageHistory.svelte';
import Info from '../svelte/pages/inventory/SpoolInfoCard.svelte';
import InventoryInfo from '../svelte/pages/inventory/InventorySpoolInfoCard.svelte';
import Detail from '../svelte/pages/inventory/SpoolDetailModal.svelte';
import Link from '../svelte/pages/inventory/KioskLinkSpoolModal.svelte';
import Stock from '../svelte/pages/inventory/StockChart.svelte';
import Usage from '../svelte/pages/inventory/UsageChart.svelte';
import { kiosk } from '../svelte/pages/inventory/kiosk.svelte';
import Settings from '../svelte/pages/SpoolBuddySettingsPage.svelte';
import CalibrationPage from '../svelte/pages/SpoolBuddyCalibrationPage.svelte';
import Bulk from '../svelte/pages/inventory/BulkEditSpoolsModal.svelte';
import Device from '../svelte/pages/inventory/DeviceTab.svelte';
import Dashboard from '../svelte/pages/SpoolBuddyDashboard.svelte';
import Diagnostic from '../svelte/pages/inventory/DiagnosticModal.svelte';
import Alert from '../svelte/pages/inventory/AlertBanner.svelte';
import Margin from '../svelte/pages/inventory/SafetyMarginField.svelte';
import List from '../svelte/pages/inventory/ShoppingListPanel.svelte';
import Updates from '../svelte/pages/inventory/UpdatesTab.svelte';
import { connectKiosk } from '../svelte/pages/inventory/kiosk.svelte';
import WriteTag from '../svelte/pages/SpoolBuddyWriteTagPage.svelte';
import { connectFleet } from '../svelte/pages/fleet/live.svelte';
import { auth } from '../svelte/auth.svelte';
import Inventory from '../svelte/pages/InventoryPage.svelte';
import Forecast from '../svelte/pages/inventory/ForecastPanel.svelte';
import Ams from '../svelte/pages/SpoolBuddyAmsPage.svelte';
import { queryKeys } from '../api/queryKeys';
import Assign from '../svelte/pages/inventory/AssignSpoolModal.svelte';
import Group from '../svelte/pages/inventory/SpoolTableGroup.svelte';
import Logistics from '../svelte/pages/inventory/CartLogisticsRow.svelte';
import TouchForm from '../svelte/pages/inventory/NewSpoolTouchForm.svelte';
import i18n from '../i18n';
import { toasts } from '../svelte/toast.svelte';
import { server } from './mocks/server';
import { http, HttpResponse } from 'msw';
import KioskInventory from '../svelte/pages/SpoolBuddyInventoryPage.svelte';
import Configure from '../svelte/pages/inventory/ConfigureAmsSlotModal.svelte';
import AssignToAms from '../svelte/pages/inventory/AssignToAmsModal.svelte';

const originalURL = URL;
const originalSocket = WebSocket;
const mounted: object[] = [];
function render(component, props = {}) {
  const instance = mount(component, { target: document.body, props });
  mounted.push(instance);
  flushSync();
}
const buttons = () => [...document.querySelectorAll('button')];
function click(button: HTMLButtonElement) {
  button.click();
  flushSync();
}
const noop = () => {};
const spool = {
  k_profiles: [{ k_value: 0.02 }],
  id: 8,
  label_weight: 1000,
  core_weight: 200,
  weight_used: 0,
  material: 'PLA',
  rgba: 'FFFFFFFF',
};
const forecast = {
  group: { key: 'PLA', material: 'PLA', spools: [spool] },
  dailyRateG: 1000,
  totalRemainingG: 500,
  reorderPointG: 0,
};
const device = {
  calibration_factor: 1,
  device_id: 'scale',
  display_brightness: 50,
  display_blank_timeout: 60,
  backend_url: 'https://example.test',
};
const initial = $state.snapshot(kiosk.sbState);
afterEach(async () => {
  for (const instance of mounted.splice(0)) await unmount(instance);
  document.body.replaceChildren();
  document.body.style.overflow = '';
  kiosk.sbState = { ...initial };
  kiosk.selectedPrinterId = null;
  auth.authEnabled = true;
  auth.user = null;
  auth.loading = true;
  queryClient.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.stubGlobal('URL', originalURL);
  vi.stubGlobal('WebSocket', originalSocket);
  localStorage.clear();
});

it('keeps only unique known columns with valid flags and rejects obsolete sorts', () => {
  vi.spyOn(localStorage, 'getItem').mockReturnValueOnce(
    JSON.stringify([
      { id: 'id', visible: false },
      { id: 'id', visible: true },
      { id: 'brand', visible: 'bad' },
    ]),
  );
  const columns = loadColumnConfig();
  expect(columns.filter((c) => c.id === 'id')).toEqual([{ id: 'id', label: '#', visible: false }]);
  expect(columns.find((c) => c.id === 'brand')?.visible).toBe(true);
  for (const sort of [
    { column: 'constructor', direction: 'asc' },
    { column: 'id', direction: 'up' },
  ]) {
    vi.mocked(localStorage.getItem).mockReturnValueOnce(JSON.stringify(sort));
    expect(loadSortState()).toBeNull();
  }
});
it('does not advertise unsupported print counters', () => {
  expect(loadColumnConfig().filter((c) => c.id.startsWith('printed_'))).toEqual([]);
});
it('counts the oldest day even when its use differs from the next day', () => {
  const stats = computeHistoryRate([
    { created_at: '2026-01-01', weight_used: 100 },
    { created_at: '2026-01-02', weight_used: 10 },
  ]);
  expect(stats?.rate).toBeCloseTo((100 + 10 * 2 ** (1 / 30)) / (1 + 2 ** (1 / 30)));
});
it('keeps the original sparse AMS slot numbers', () => {
  const slots = [];
  render(AmsUnit, {
    unit: { id: 0, tray: [1, 3].map((id) => ({ id, tray_type: 'PLA', tray_color: 'FFFFFFFF' })) },
    onConfigureSlot: (_, i, tray) => slots.push([i, tray?.id]),
  });
  buttons().forEach(click);
  expect(slots).toEqual([
    [0, undefined],
    [1, 1],
    [2, undefined],
    [3, 3],
  ]);
});
it('combines card styles', () => {
  render(Card, { class: 'outer', className: 'inner' });
  expect(document.body.firstElementChild).toHaveClass('card-shadow', 'outer', 'inner');
});
it('exposes filter state', () => {
  render(FilterPill, { active: true, label: 'PLA', onClick: noop });
  expect(buttons()[0]).toHaveAttribute('aria-pressed', 'true');
});
it('names each page control', () => {
  render(Pagination, { pageIndex: 1, pageSize: 15, totalRows: 45, totalPages: 3, t: (k) => k });
  expect(
    new Set(
      buttons()
        .map((b) => b.ariaLabel)
        .filter(Boolean),
    ).size,
  ).toBe(4);
});
it('names the setting edit button and its input', () => {
  let editing = $state(false);
  render(Setting, {
    label: 'Lead time',
    get editing() {
      return editing;
    },
    onEdit: () => (editing = true),
  });
  expect(buttons()[0]).toHaveAccessibleName(/Lead time/);
  click(buttons()[0]);
  expect(document.querySelector('input')).toHaveAccessibleName('Lead time');
});
it('reopens the focused picker with click or ArrowDown', () => {
  render(Search, { value: '', options: [{ label: 'PLA', value: 'PLA' }] });
  const input = document.querySelector('input')!;
  input.focus();
  for (const key of ['click', 'ArrowDown']) {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(buttons()).toHaveLength(0);
    if (key === 'click') input.click();
    else input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    flushSync();
    expect(buttons()).toHaveLength(1);
  }
});
it('keeps focus in a pending confirmation', () => {
  let loading = $state(false);
  render(Confirm, {
    title: 'Delete',
    message: 'Sure?',
    get isLoading() {
      return loading;
    },
    onConfirm: () => (loading = true),
    onCancel: noop,
  });
  click(buttons().at(-1)!);
  expect(document.querySelector('[role=dialog]')).toHaveFocus();
});
it('clears a mismatched catalog entry even when two weights match', () => {
  let id = $state<number | null>(1);
  render(WeightPicker, {
    catalog: [100, 200, 200].map((weight, i) => ({ id: i + 1, name: String(i), weight })),
    value: 200,
    get catalogId() {
      return id;
    },
    onCatalogIdChange: (v) => (id = v),
  });
  const selected = () => id;
  expect(selected()).toBeNull();
});
it('preserves a preexisting scroll lock when a closed picker unmounts', async () => {
  document.body.style.overflow = 'hidden';
  render(Link, { isOpen: false, untaggedSpools: [] });
  await unmount(mounted.pop()!);
  expect(document.body.style.overflow).toBe('hidden');
});
it.each([AddToCart, Detail])('contains keyboard focus and dismisses on Escape', (component) => {
  let closed = false;
  render(component, { forecast, spool, sbState: { deviceOnline: false }, onClose: () => (closed = true) });
  expect(document.querySelector('[role=dialog]')?.contains(document.activeElement)).toBe(true);
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
  expect(closed).toBe(true);
});
it.each(['', '101'])('rejects invalid duration quantity %s', (value) => {
  const orders = [];
  render(AddToCart, { forecast, onAdd: (order) => orders.push(order) });
  click(buttons()[2]);
  const input = document.querySelector<HTMLInputElement>('input[type=number]')!;
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  expect(orders).toHaveLength(0);
});
it('keeps one cart request pending across repeated submits', () => {
  let orders = 0;
  render(AddToCart, {
    forecast,
    onAdd: () => {
      orders++;
      return new Promise(noop);
    },
  });
  for (let i = 0; i < 2; i++)
    document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  expect(orders).toBe(1);
});
it.each([Scale, Calibration])('requires stable scale data then device confirmation', async (component) => {
  vi.spyOn(spoolbuddyApi, 'tare').mockResolvedValue({});
  let stable = $state(false);
  let sample = $state({ ...device, last_calibrated_at: null });
  render(component, {
    get device() {
      return sample;
    },
    rawAdc: 123,
    weight: 0,
    get weightStable() {
      return stable;
    },
  });
  click(buttons().at(-1)!);
  expect(buttons().at(-1)).toBeDisabled();
  stable = true;
  flushSync();
  click(buttons().at(-1)!);
  await tick();
  expect(buttons()).toHaveLength(2);
  sample.last_calibrated_at = '2026-01-01';
  flushSync();
  expect(buttons().length).toBeGreaterThan(2);
});
it('preserves pending brightness across a stale poll and a second edit', async () => {
  vi.useFakeTimers();
  let saved;
  vi.spyOn(spoolbuddyApi, 'updateDisplay').mockImplementation(async (_, brightness, timeout) => {
    saved = { brightness, timeout };
  });
  let current = $state.raw(device);
  render(Display, {
    get device() {
      return current;
    },
    onBrightnessChange: noop,
  });
  const slider = document.querySelector('input')!;
  slider.value = '80';
  slider.dispatchEvent(new Event('input', { bubbles: true }));
  current = { ...device };
  flushSync();
  click(buttons()[2]);
  await vi.advanceTimersByTimeAsync(350);
  expect(saved).toEqual({ brightness: 80, timeout: 120 });
});
it.each([Info, InventoryInfo])('blocks overlapping inline weight sync', async (component) => {
  vi.spyOn(spoolbuddyApi, 'updateSpoolWeight').mockImplementation(() => new Promise(noop));
  render(component, { spool, scaleWeight: 850, liveScaleWeight: 850, onClose: noop });
  const sync = document.querySelector<HTMLButtonElement>('button[title="Sync Weight"]')!;
  click(sync);
  expect(sync).toBeDisabled();
});
it('reports usage history failures and allows retry', async () => {
  queryClient.setQueryDefaults(['spool-usage'], { retry: false });
  vi.spyOn(api, 'getSpoolUsageHistory').mockRejectedValueOnce(new Error('offline')).mockResolvedValue([]);
  render(History, { spoolId: 8 });
  await vi.waitFor(() => expect(document.body.textContent).toMatch(/Retry/i));
  click(buttons()[0]);
  await vi.waitFor(() => expect(document.body.textContent).toMatch(/No usage recorded/i));
});
it('hides off-chart outages', () => {
  render(Stock, { rows: [{ day: 0 }, { day: 365 }], series: [], outage: 400 });
  expect(document.querySelectorAll('line[stroke="#ef4444"]')).toHaveLength(0);
});
it('draws through tomorrow when stock runs out in one day', () => {
  render(Usage, { forecasts: [forecast], days: 7 });
  expect(document.querySelector('polyline')?.getAttribute('points')?.trim().split(/\s+/).length).toBe(2);
});
it.each([Settings, CalibrationPage])('does not offer another device for an unmatched scale', (component) => {
  kiosk.sbState = {
    ...initial,
    deviceId: 'unknown',
    weightDeviceId: 'unknown',
    weight: 0,
    weightStable: true,
    rawAdc: 10,
  };
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([device]);
  queryClient.setQueryData(['spoolbuddy-devices'], [device]);
  render(component);
  expect(document.body.textContent).toContain('No SpoolBuddy device');
});

it('shows saved calibration for a sole scale without accepting a reading from another scale', () => {
  kiosk.sbState = { ...initial, deviceId: null, weightDeviceId: null };
  queryClient.setQueryData(['spoolbuddy-devices'], [device]);
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([device]);
  render(CalibrationPage);
  expect(document.body.textContent).toContain('1.00');
  kiosk.sbState = {
    ...initial, deviceId: device.device_id, weightDeviceId: 'other', weight: 312.99, rawAdc: 55, weightStable: true,
  };
  flushSync();
  expect(document.body.textContent).not.toContain('312.99');
  expect(document.body.textContent).toContain('No SpoolBuddy device');
});

function fill(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}
it('blocks invalid thresholds and freezes fields while applying', () => {
  vi.spyOn(api, 'getCloudStatus').mockResolvedValue({ is_authenticated: false });
  vi.spyOn(api, 'orcaCloudStatus').mockResolvedValue({ connected: false });
  vi.spyOn(api, 'getLocalPresets').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'getBuiltinFilaments').mockResolvedValue([]);
  let pending = $state(false);
  render(Bulk, {
    isOpen: true,
    get isPending() {
      return pending;
    },
    selectedCount: 2,
    availableLocations: [],
    availableMaterials: [],
    availableSubtypes: [],
    availableBrands: [],
    availableCategories: [],
    availableSlicerFilaments: [],
    availableSlicerFilamentNames: [],
  });
  const field = document.querySelectorAll('input[type=checkbox]').item(13);
  click(field);
  const number = document.querySelector('#bulk-low_stock_threshold_pct');
  fill(number, '100');
  expect.soft(buttons().at(-1)).toBeDisabled();
  fill(number, '99');
  expect(buttons().at(-1)).toBeEnabled();
  pending = true;
  flushSync();
  expect(field).toBeDisabled();
  expect(document.querySelector('[role=dialog]')).toHaveFocus();
});
it('clears the device token after a successful save', async () => {
  vi.spyOn(spoolbuddyApi, 'updateSystemConfig').mockResolvedValue({});
  render(Device, { device });
  const token = document.querySelector('input[type=password]');
  fill(token, 'test-input');
  click(buttons().find((b) => b.textContent.includes('Save')));
  await tick();
  expect(token.value).toBe('');
});
it('reports failed diagnostics immediately', async () => {
  vi.useFakeTimers();
  vi.spyOn(spoolbuddyApi, 'queueDiagnostics').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'getDiagnosticResult').mockRejectedValue(new Error('permission denied'));
  render(Diagnostic, { type: 'scale', deviceId: 'scale', onClose: noop });
  click(buttons().find((b) => b.textContent.includes('Run')));
  await vi.advanceTimersByTimeAsync(550);
  expect(document.body.textContent).toContain('permission denied');
});
it('keeps orders unavailable in a read-only alert', () => {
  render(Alert, { forecast });
  expect(buttons()).toHaveLength(0);
});
it('does not convert grams to days without consumption', () => {
  render(Margin, { dailyRateG: 0, value: 100, unit: 'g', editing: false });
  expect(document.body.textContent).not.toContain('Infinity');
});
it('protects spreadsheet cells when downloading the shopping list', async () => {
  let csv;
  vi.stubGlobal(
    'URL',
    class extends URL {
      static createObjectURL(blob) {
        csv = blob;
        return 'blob:test';
      }
      static revokeObjectURL() {}
    },
  );
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(noop);
  render(List, {
    items: [{ id: 1, material: '+PLA', note: '=1+1', quantity_spools: 1, status: 'pending' }],
    forecasts: [],
    globalLeadTime: 0,
  });
  click(buttons().find((b) => b.textContent.includes('CSV')));
  const reader = new FileReader();
  const result = new Promise((resolve) => (reader.onload = () => resolve(reader.result)));
  reader.readAsText(csv);
  expect(await result).toContain('"\'+PLA"');
  expect(reader.result).toContain('"\'=1+1"');
});
it('prefers an exact UID over an earlier suffix and suppresses ambiguous matches', async () => {
  const data = ['AA1122', '1122', 'BB1122'].map((tag_uid, id) => ({
    ...spool,
    id,
    tag_uid,
    material: ['ABS', 'PETG', 'ASA'][id],
  }));
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue({ spoolman_enabled: 'false' });
  vi.spyOn(api, 'getSpools').mockResolvedValue(data);
  vi.spyOn(api, 'getPrinters').mockResolvedValue([]);
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([]);
  kiosk.sbState = { ...initial, deviceOnline: true, unknownTagUid: '11:22' };
  render(Dashboard);
  await vi.waitFor(() => expect(document.body.textContent).toContain('PETG'));
  kiosk.sbState.unknownTagUid = '22';
  flushSync();
  expect(document.body.textContent).not.toMatch(/ABS|PETG|ASA/);
});

it('discards the previous scale sample on a different device event', () => {
  const disconnect = connectKiosk();
  try {
    window.dispatchEvent(
      new CustomEvent('spoolbuddy-weight', {
        detail: { device_id: 'A', weight_grams: 20, raw_adc: 150, stable: true },
      }),
    );
    expect(kiosk.sbState.rawAdc).toBe(150);
    window.dispatchEvent(new CustomEvent('spoolbuddy-online', { detail: { device_id: 'B' } }));
    expect(kiosk.sbState.rawAdc).toBeNull();
    expect(kiosk.sbState.weight).toBeNull();
  } finally {
    disconnect();
  }
});
it('does not silently select the first of multiple registered units', () => {
  const devices = [device, { ...device, device_id: 'B' }];
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue(devices);
  queryClient.setQueryData(['spoolbuddy-devices'], devices);
  render(Settings);
  expect(document.querySelector('input[type=password]')).toBeNull();
});
it('recovers update controls after an error between polls', async () => {
  let current = $state({ ...device, online: true, update_status: 'idle', update_message: '' });
  vi.spyOn(spoolbuddyApi, 'triggerUpdate').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'checkDaemonUpdate').mockResolvedValue({});
  render(Updates, {
    get device() {
      return current;
    },
  });
  click(buttons().find((b) => /Force Update/i.test(b.textContent)));
  await tick();
  current.update_status = 'error';
  current.update_message = 'fixture error';
  flushSync();
  expect(buttons().some((b) => /Force Update/i.test(b.textContent))).toBe(true);
});
it('never changes the confirmed quick-add tag when a second scan arrives', async () => {
  const config = { spoolman_enabled: 'true', spoolman_url: 'fixture' };
  queryClient.setQueryData(['spoolman-settings'], config);
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue(config);
  vi.spyOn(api, 'getSpoolmanSlotAssignments').mockResolvedValue([]);
  vi.spyOn(api, 'getSpoolmanInventorySpools').mockResolvedValue([]);
  vi.spyOn(api, 'getPrinters').mockResolvedValue([]);
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([]);
  let finish;
  vi.spyOn(api, 'createSpoolmanInventorySpool').mockImplementation(
    () => new Promise((resolve) => (finish = resolve)),
  );
  let linked;
  vi.spyOn(api, 'linkTagToSpoolmanSpool').mockImplementation(async (_, tag) => {
    linked = tag.tag_uid;
    return spool;
  });
  kiosk.sbState = { ...initial, deviceOnline: true, unknownTagUid: 'AA110011' };
  render(Dashboard);
  await tick();
  click(buttons().find((b) => /Add to Inventory/i.test(b.textContent)));
  click(buttons().find((b) => /Add Anyway/i.test(b.textContent)));
  kiosk.sbState.unknownTagUid = 'BB220022';
  flushSync();
  expect.soft(document.body.textContent).not.toContain('Add Anyway');
  finish(spool);
  await tick();
  expect(linked).toBe('AA110011');
});

function writeFixture(spools, settings = Promise.resolve({ spoolman_enabled: 'false' })) {
  vi.spyOn(api, 'getSpoolmanSettings').mockReturnValue(settings);
  vi.spyOn(api, 'getSpools').mockResolvedValue(spools);
  vi.spyOn(api, 'getSettings').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([{ ...device, online: true }]);
  render(WriteTag);
}
it('reserves UUID-only spools for the replace tab and warns about replacement', async () => {
  writeFixture([{ ...spool, tray_uuid: '00112233445566778899001122334455' }]);
  await vi.waitFor(() => expect(queryClient.getQueryData(['inventory-spools', 'write-tag'])).toBeDefined());
  expect.soft(document.body.textContent).not.toContain('PLA');
  click(buttons()[2]);
  click(buttons().find((b) => b.textContent.includes('PLA')));
  expect(document.body.textContent).toMatch(/Old tag/i);
});
it('keeps new spool creation unavailable until source settings resolve', () => {
  writeFixture([], new Promise(noop));
  expect(buttons()[1]).toBeDisabled();
});
it('ignores unsolicited results, holds selection and keeps failed cancellation visible', async () => {
  vi.spyOn(spoolbuddyApi, 'writeTag').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'cancelWrite').mockRejectedValue(new Error('cancel unavailable'));
  writeFixture([spool]);
  const result = (detail) => {
    window.dispatchEvent(new CustomEvent('spoolbuddy-tag-written', { detail }));
    flushSync();
  };
  await vi.waitFor(() => expect(document.body.textContent).toContain('PLA'));
  click(buttons().find((b) => b.textContent.includes('PLA')));
  click(buttons().find((b) => b.textContent.includes('Write Tag')));
  await tick();
  expect.soft(buttons()[1]).toBeDisabled();
  click(buttons().find((b) => b.textContent.includes('Cancel')));
  await tick();
  expect.soft(document.body.textContent).toContain('cancel unavailable');
  result({ device_id: 'another', spool_id: spool.id });
  expect.soft(document.body.textContent).toMatch(/Writing tag/i);
  result({ data: { device_id: device.device_id, spool_id: spool.id } });
  expect(document.body.textContent).toMatch(/written successfully/i);
});
it('ignores malformed write events when nothing was queued', () => {
  writeFixture([]);
  window.dispatchEvent(new CustomEvent('spoolbuddy-tag-written', { detail: {} }));
  flushSync();
  expect(document.body.textContent).not.toMatch(/written successfully/i);
});

it('routes link failures only to the device with the pending write', async () => {
  vi.spyOn(api, 'getWebSocketToken').mockResolvedValue({ token: '' });
  vi.spyOn(spoolbuddyApi, 'writeTag').mockResolvedValue({});
  const sockets = [];
  class FixtureSocket {
    constructor() {
      sockets.push(this);
    }
    close() {}
  }
  vi.stubGlobal('WebSocket', FixtureSocket);
  const close = connectFleet();
  try {
    writeFixture([spool]);
    await vi.waitFor(() => expect(document.body.textContent).toContain('PLA'));
    click(buttons().find((b) => b.textContent.includes('PLA')));
    click(buttons().find((b) => b.textContent.includes('Write Tag')));
    await tick();
    for (const device_id of ['other', device.device_id]) {
      sockets[0].onmessage({
        data: JSON.stringify({
          type: 'spoolbuddy_tag_link_failed',
          device_id,
          spool_id: spool.id,
          message: 'fixture link failed',
        }),
      });
      flushSync();
      if (device_id === 'other') expect(document.body.textContent).toMatch(/Writing tag/i);
    }
    expect(document.body.textContent).toContain('fixture link failed');
  } finally {
    close();
  }
});

function inventoryFixture() {
  vi.spyOn(api, 'getSettings').mockResolvedValue({});
  vi.spyOn(api, 'getLocations').mockResolvedValue([]);
  vi.spyOn(api, 'getAssignments').mockResolvedValue([]);
  vi.spyOn(api, 'getSpoolCatalog').mockResolvedValue([]);
}
it('hides local rows and actions until source settings succeed', async () => {
  inventoryFixture();
  vi.spyOn(api, 'getSpoolmanSettings').mockImplementation(() => new Promise(noop));
  vi.spyOn(api, 'getSpools').mockResolvedValue([spool]);
  render(Inventory);
  await tick();
  expect(document.body.textContent).not.toContain('Add Spool');
  expect(queryClient.getQueryData(['inventory-spools'])).toBeUndefined();
});
it('clears selections across pages and navigates back immediately after a page disappears', async () => {
  inventoryFixture();
  const data = Array.from({ length: 31 }, (_, i) => ({ ...spool, id: i + 1, material: 'SKU' + i }));
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue({ spoolman_enabled: 'false' });
  vi.spyOn(api, 'getSpools').mockResolvedValue(data);
  render(Inventory);
  await vi.waitFor(() => expect(document.body.textContent).toContain('SKU0'));
  click(document.querySelector('tbody input[type=checkbox]'));
  expect(document.body.textContent).toContain('1 selected');
  click(
    buttons().find(
      (b) => b.title === 'Last page' || b.ariaLabel === 'Last page' || b.ariaLabel === 'common.lastPage',
    ),
  );
  expect.soft(document.body.textContent).not.toContain('1 selected');
  queryClient.setQueryData(['inventory-spools'], data.slice(0, 30));
  flushSync();
  expect(document.body.textContent).toContain('SKU15');
  const first = buttons().find(
    (b) => b.title === 'First page' || b.ariaLabel === 'First page' || b.ariaLabel === 'common.firstPage',
  );
  click(first.nextElementSibling);
  expect(document.body.textContent).toContain('SKU0');
});
it('sorts by daily rate despite opposite lifetime usage, putting missing rates last', async () => {
  auth.authEnabled = false;
  auth.loading = false;
  vi.spyOn(api, 'getSettings').mockResolvedValue({});
  vi.spyOn(api, 'getSkuSettings').mockResolvedValue([]);
  vi.spyOn(api, 'getShoppingList').mockResolvedValue([]);
  vi.spyOn(api, 'getAllUsageHistory').mockResolvedValue([]);
  const data = [
    ['ABS', 500, 100],
    ['PLA', 100, 2],
    ['PETG', 0, 2],
  ].map(([material, weight_used, days], id) => ({
    ...spool,
    id,
    material,
    weight_used,
    created_at: new Date(Date.now() - Number(days) * 86400000).toISOString(),
  }));
  render(Forecast, { spools: data });
  const header = document.querySelectorAll('thead th')[4];
  click(header.querySelector('button') ?? header);
  const materials = () =>
    Array.from(document.querySelectorAll('tbody tr td:nth-child(2)'), (td) => td.textContent.trim());
  expect.soft(materials()).toEqual(['PLA', 'ABS', 'PETG']);
  expect(header).toHaveAttribute('aria-sort', 'descending');
  click(header.querySelector('button'));
  expect(materials()).toEqual(['ABS', 'PLA', 'PETG']);
});
it('keeps explicit slot fill without tags and dismisses the picker on a printer change', () => {
  kiosk.selectedPrinterId = 1;
  const ams = [{ id: 0, tray: [{ id: 0, tray_type: 'PLA', tray_color: 'FFFFFFFF', remain: -1 }] }];
  for (const id of [1, 2]) {
    queryClient.setQueryData(queryKeys.printerStatus(id), {
      connected: true,
      ams,
      ...(id === 1 ? { tray_now: 0, ams_extruder_map: { 0: 1 } } : {}),
    });
    queryClient.setQueryData(['printer', id], { id, nozzle_count: 2 });
    queryClient.setQueryData(['slotPresets', id], {});
    queryClient.setQueryData(['spool-assignments', id], []);
  }
  vi.spyOn(api, 'getAssignments').mockResolvedValue([]);
  vi.spyOn(api, 'getLinkedSpools').mockImplementation(() => new Promise(noop));
  queryClient.setQueryData(['settings'], {});
  queryClient.setQueryData(['spoolman-status'], { enabled: true, connected: true });
  queryClient.setQueryData(
    ['spoolman-slot-assignments-all'],
    [{ printer_id: 1, ams_id: 0, tray_id: 0, spoolman_spool_id: 8 }],
  );
  queryClient.setQueryData(['spoolman-inventory-spools', 'active'], [{ ...spool, weight_used: 250 }]);
  render(Ams);
  expect.soft(buttons()[0].querySelector('[style*="75%"]')).not.toBeNull();
  click(buttons()[0]);
  expect(document.querySelector('h2')).not.toBeNull();
  kiosk.selectedPrinterId = 2;
  flushSync();
  expect(document.querySelector('h2')).toBeNull();
  expect(buttons()[0]).not.toHaveClass('ring-bambu-green');
});

const item = { id: 9, status: 'purchased', material: 'PLA', quantity_spools: 2 };
it('only stock writers can receive a purchase, with one atomic request', async () => {
  auth.user = { id: 7, permissions: ['inventory:forecast_write'] };
  const requests = [];
  server.use(
    http.all('*/inventory/*', ({ request }) => {
      requests.push(request.method + ' ' + new URL(request.url).pathname);
      return HttpResponse.json({ ...item, status: 'received' });
    }),
  );
  render(List, { items: [item], forecasts: [], globalLeadTime: 0, canWrite: true });
  const receive = () => buttons().find((b) => /mark as received/i.test(b.title));
  expect.soft(Boolean(receive())).toBe(false);
  auth.authEnabled = false;
  flushSync();
  click(receive());
  await vi.waitFor(() => expect(requests).toEqual(['POST /api/v1/inventory/shopping-list/9/receive']));
});
it('does not offer Spoolman stock until occupied slots are known', async () => {
  inventoryFixture();
  vi.spyOn(api, 'getSpoolmanInventorySpools').mockResolvedValue([spool]);
  vi.spyOn(api, 'getSpoolmanSlotAssignments').mockImplementation(() => new Promise(noop));
  render(Assign, { isOpen: true, printerId: 1, amsId: 0, trayId: 0, spoolmanEnabled: true });
  await vi.waitFor(() =>
    expect(queryClient.getQueryData(['spoolman-inventory-spools', 'assign-modal'])).toBeDefined(),
  );
  expect(document.body.textContent).not.toContain('PLA');
});
it('opens an archived group using a button and restores the chosen member', () => {
  let expanded = $state(false);
  let restored;
  const rows = [8, 9].map((id) => ({ ...spool, id, archived_at: '2026-01-01' }));
  render(Group, {
    headerSpool: spool,
    spools: rows,
    visibleColumns: ['id'],
    t: (k) => k,
    onToggle: () => (expanded = !expanded),
    get isExpanded() {
      return expanded;
    },
    onRestore: (id) => (restored = id),
  });
  const button = document.querySelector('button[aria-expanded=false]');
  expect(button).toHaveAccessibleName(/PLA/);
  click(button);
  click(buttons().filter((b) => b.title === 'inventory.restore')[1]);
  expect(restored).toBe(9);
});
it('reports a stock break exactly at arrival', () => {
  render(Logistics, {
    item,
    globalLeadTime: 2,
    forecast: {
      ...forecast,
      stockBreakAlert: true,
      daysRemaining: 2,
      effectiveLeadTimeDays: 2,
      totalRemainingG: 2000,
      totalLabelG: 2000,
      totalSpools: 2,
    },
  });
  expect(document.body.textContent).toContain('Stock break in 2d');
});
it('keeps global lead time hidden from a forecast-only writer', () => {
  auth.user = { id: 7, permissions: ['inventory:forecast_read', 'inventory:forecast_write'] };
  vi.spyOn(api, 'getSettings').mockResolvedValue({});
  vi.spyOn(api, 'getSkuSettings').mockResolvedValue([]);
  vi.spyOn(api, 'getShoppingList').mockResolvedValue([]);
  vi.spyOn(api, 'getAllUsageHistory').mockResolvedValue([]);
  render(Forecast, { spools: [] });
  expect(document.body.textContent).not.toContain('Global lead time');
});
it('shows unique Orca preset names without waiting on Bambu', async () => {
  vi.spyOn(api, 'getCloudStatus').mockImplementation(() => new Promise(noop));
  vi.spyOn(api, 'orcaCloudStatus').mockResolvedValue({ connected: true });
  vi.spyOn(api, 'orcaCloudListProfiles').mockResolvedValue({
    filament: ['A', 'B'].map((setting_id) => ({ name: 'Fixture PLA', setting_id })),
  });
  vi.spyOn(api, 'getLocalPresets').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'getBuiltinFilaments').mockResolvedValue([]);
  render(Bulk, {
    isOpen: true,
    isPending: false,
    selectedCount: 2,
    availableLocations: [],
    availableMaterials: [],
    availableSubtypes: [],
    availableBrands: [],
    availableCategories: [],
    availableSlicerFilaments: [],
    availableSlicerFilamentNames: [],
  });
  click(document.querySelectorAll('input[type=checkbox]').item(6));
  document.querySelector('#bulk-slicer_filament_name').focus();
  await vi.waitFor(() =>
    expect(buttons().filter((b) => b.textContent.trim() === 'Fixture PLA')).toHaveLength(1),
  );
});
it('reports zero successes on a failed Spoolman bulk creation', async () => {
  inventoryFixture();
  vi.spyOn(api, 'getCloudStatus').mockResolvedValue({ is_authenticated: false });
  vi.spyOn(api, 'orcaCloudStatus').mockResolvedValue({ connected: false });
  vi.spyOn(api, 'getLocalPresets').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'getBuiltinFilaments').mockResolvedValue([]);
  vi.spyOn(api, 'getPrinters').mockResolvedValue([]);
  vi.spyOn(api, 'getColorCatalog').mockResolvedValue([]);
  vi.spyOn(api, 'getSpoolmanInventorySpools').mockResolvedValue([]);
  vi.spyOn(api, 'bulkCreateSpoolmanInventorySpools').mockResolvedValue({
    created: [],
    failed_count: 2,
    requested_count: 2,
  });
  render(TouchForm, { currencySymbol: 'USD', spoolmanMode: true, t: i18n.getFixedT('en'), onCreated: noop });
  const material = document.querySelector('select');
  material.value = 'PLA';
  material.dispatchEvent(new Event('change', { bubbles: true }));
  click(buttons()[1]);
  click(document.querySelector('[role=switch]'));
  fill(document.querySelector('#spool-quantity'), '2');
  click(buttons().at(-1));
  await vi.waitFor(() => expect(document.body.textContent).toContain('0 of 2 spools created'));
});
it('sends the displayed normalized weight and reports sync failure', async () => {
  let saved;
  vi.spyOn(spoolbuddyApi, 'updateSpoolWeight').mockImplementation(async (_, weight) => {
    saved = weight;
    throw new Error('offline');
  });
  render(Info, { spool, scaleWeight: -20, onClose: noop });
  click(document.querySelector('button[title="Sync Weight"]'));
  await tick();
  expect(saved).toBe(0);
  expect(toasts.at(-1)?.type).toBe('error');
});
it('preserves the original device for cancellation after another device comes online', async () => {
  let cancelled;
  vi.spyOn(spoolbuddyApi, 'writeTag').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'cancelWrite').mockImplementation(async (id) => {
    cancelled = id;
    return { status: 'ok' };
  });
  writeFixture([spool]);
  await vi.waitFor(() => expect(document.body.textContent).toContain('PLA'));
  click(buttons().find((b) => b.textContent.includes('PLA')));
  click(buttons().find((b) => b.textContent.includes('Write Tag')));
  await tick();
  queryClient.setQueryData(['spoolbuddy-devices'], [{ ...device, device_id: 'new', online: true }]);
  flushSync();
  click(buttons().find((b) => b.textContent.includes('Cancel')));
  await tick();
  expect(cancelled).toBe(device.device_id);
});
it('keeps a failed device query distinct from an empty list and allows retry', async () => {
  queryClient.setQueryDefaults(['spoolbuddy-devices'], { retry: false });
  vi.spyOn(spoolbuddyApi, 'getDevices').mockRejectedValueOnce(new Error('offline')).mockResolvedValue([]);
  render(Settings);
  expect.soft(document.body.textContent).not.toContain('No SpoolBuddy device');
  await vi.waitFor(() => expect(document.body.textContent).toContain('Retry'));
  click(buttons().find((b) => b.textContent.includes('Retry')));
  await vi.waitFor(() => expect(document.body.textContent).toContain('No SpoolBuddy device'));
});
it('does not save a draft margin unit when saving lead time', async () => {
  auth.authEnabled = false;
  vi.spyOn(api, 'getSettings').mockResolvedValue({});
  vi.spyOn(api, 'getSkuSettings').mockResolvedValue([]);
  vi.spyOn(api, 'getShoppingList').mockResolvedValue([]);
  vi.spyOn(api, 'getAllUsageHistory').mockResolvedValue([]);
  let persisted;
  vi.spyOn(api, 'upsertSkuSettings').mockImplementation(async (data) => {
    persisted = data;
    return data;
  });
  render(Forecast, { spools: [spool] });
  click(document.querySelector('tbody tr'));
  const editors = [...document.querySelectorAll('tbody tr:nth-child(2) button')];
  click(editors[0]);
  click(editors[1]);
  click(buttons().find((b) => b.textContent.trim() === 'g'));
  fill(document.querySelector('tbody form input'), '5');
  click(document.querySelector('tbody form button[type=submit]'));
  await vi.waitFor(() =>
    expect(persisted).toMatchObject({
      lead_time_days: 5,
      safety_margin_unit: 'days',
      safety_margin_value: 14,
    }),
  );
  expect(document.querySelector('tbody form input')).toHaveAttribute('max', '10000');
});
it('recovers update controls after the device does not acknowledge the request', async () => {
  vi.useFakeTimers();
  vi.spyOn(spoolbuddyApi, 'triggerUpdate').mockResolvedValue({});
  vi.spyOn(spoolbuddyApi, 'checkDaemonUpdate').mockResolvedValue({});
  render(Updates, { device: { ...device, online: true, update_status: 'idle' } });
  click(buttons().find((b) => /Force Update/i.test(b.textContent)));
  await vi.advanceTimersByTimeAsync(16000);
  expect(buttons().some((b) => /Force Update/i.test(b.textContent))).toBe(true);
});
it('switches from spool detail to AMS assignment without leaving the detail overlay in front', async () => {
  inventoryFixture();
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([]);
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue({ spoolman_enabled: 'false' });
  vi.spyOn(api, 'getSpools').mockResolvedValue([spool]);
  render(KioskInventory);
  await vi.waitFor(() =>
    expect(buttons().filter((b) => b.textContent.includes('PLA')).length).toBeGreaterThan(1),
  );
  click(
    buttons()
      .filter((b) => b.textContent.includes('PLA'))
      .at(-1),
  );
  expect(document.querySelector('[role=dialog]')).not.toBeNull();
  click(buttons().find((b) => b.textContent.includes('Assign to AMS')));
  expect(document.querySelector('h2')?.textContent).toContain('Assign to AMS');
  expect(document.querySelectorAll('[role=dialog]')).toHaveLength(0);
});
it('keeps the assignment picker open when Escape dismisses its mismatch confirmation', async () => {
  const status = {
    connected: true,
    ams: [{ id: 0, tray: [{ id: 0, tray_type: 'ABS', tray_color: 'FFFFFFFF', remain: 65 }] }],
  };
  inventoryFixture();
  vi.spyOn(api, 'getPrinterStatus').mockResolvedValue(status);
  vi.spyOn(api, 'getPrinter').mockResolvedValue({ id: 1 });
  vi.spyOn(api, 'getSpoolmanSettings').mockResolvedValue({ spoolman_enabled: 'false' });
  vi.spyOn(api, 'getSpools').mockResolvedValue([spool]);
  vi.spyOn(spoolbuddyApi, 'getDevices').mockResolvedValue([]);
  kiosk.selectedPrinterId = 1;
  render(KioskInventory);
  await vi.waitFor(() =>
    expect(buttons().filter((b) => b.textContent.includes('PLA')).length).toBeGreaterThan(1),
  );
  click(
    buttons()
      .filter((b) => b.textContent.includes('PLA'))
      .at(-1),
  );
  click(buttons().find((b) => b.textContent.includes('Assign to AMS')));
  await vi.waitFor(() => expect(document.querySelector('[title="AMS Slot 1"]')).not.toBeNull());
  click(document.querySelector('[title="AMS Slot 1"]'));
  expect(document.body.textContent).toContain('Assign Anyway');
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  flushSync();
  expect(document.body.textContent).not.toContain('Assign Anyway');
  expect(document.querySelector('h2')?.textContent).toContain('Assign to AMS');
});
function configureFixture(fullScreen: boolean) {
  vi.spyOn(window, 'requestAnimationFrame').mockReturnValue(0);
  vi.spyOn(api, 'getCloudSettings').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'orcaCloudListProfiles').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'getLocalPresets').mockResolvedValue({ filament: [] });
  vi.spyOn(api, 'getBuiltinFilaments').mockResolvedValue([{ name: 'Bambu PLA Basic', filament_id: 'GFA00' }]);
  vi.spyOn(api, 'getColorCatalog').mockResolvedValue([]);
  vi.spyOn(api, 'getSlicerPrinterModels').mockResolvedValue({});
  vi.spyOn(api, 'getKProfiles').mockResolvedValue({
    profiles: [1, 2].map((slot_id) => ({
      name: 'Bambu PLA Basic',
      filament_id: 'GFA00',
      extruder_id: slot_id - 1,
      slot_id,
      k_value: '0.0' + slot_id,
    })),
  });
  render(Configure, {
    isOpen: true,
    printerId: 1,
    slotInfo: { amsId: 0, trayId: 0, savedPresetId: 'builtin_GFA00', location: 'Fixture' },
    fullScreen,
    onClose: noop,
  });
}
it.each([true, false])(
  'selects the second identically named K profile with fullscreen %s',
  async (fullScreen) => {
    configureFixture(fullScreen);
    await vi.waitFor(() => expect(document.querySelectorAll('select option')).toHaveLength(3));
    const select = document.querySelector('select');
    select.selectedIndex = 2;
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(document.body.textContent).toContain('K=0.02 from printer calibration');
  },
);
it('prevents Configure during a pending Reset', async () => {
  vi.spyOn(api, 'resetAmsSlot').mockImplementation(() => new Promise(noop));
  configureFixture(false);
  const configure = buttons().find((b) => b.textContent.includes('Configure Slot'));
  expect(configure).toBeEnabled();
  click(buttons().find((b) => b.textContent.includes('Reset Slot')));
  await tick();
  expect(configure).toBeDisabled();
});
it('refreshes the previously cached local slot binding after assignment', async () => {
  inventoryFixture();
  const status = { connected: true, ams: [{ id: 0, tray: [] }] };
  vi.spyOn(api, 'getPrinterStatus').mockResolvedValue(status);
  vi.spyOn(api, 'getPrinter').mockResolvedValue({ id: 1 });
  let assignments = [];
  vi.mocked(api.getAssignments).mockImplementation(async () => assignments);
  vi.spyOn(api, 'assignSpool').mockImplementation(async (data) => {
    assignments = [{ ...data, spool }];
    return assignments[0];
  });
  queryClient.setQueryData(['spool-assignments', 1], []);
  render(AssignToAms, { isOpen: true, printerId: 1, spool, onClose: noop });
  await vi.waitFor(() => expect(document.querySelector('[title="AMS Slot 1"]')).not.toBeNull());
  click(document.querySelector('[title="AMS Slot 1"]'));
  await vi.waitFor(() =>
    expect(queryClient.getQueryData(['spool-assignments', 1])).toMatchObject([{ spool_id: 8, tray_id: 0 }]),
  );
});
