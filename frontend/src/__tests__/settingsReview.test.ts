import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount, type Component } from 'svelte';
import { api, multiVirtualPrinterApi } from '../api/client';
import { queryClient as cache } from '../svelte/pages/inventory/query.svelte';
import { auth } from '../svelte/auth.svelte';
import Settings from '../svelte/pages/SettingsPage.svelte';
import Notifications from '../svelte/pages/NotificationsPage.svelte';
import AddPlug from '../svelte/pages/settings/AddSmartPlugModal.svelte';
import Plug from '../svelte/pages/settings/SmartPlugCard.svelte';
import AddProvider from '../svelte/pages/settings/AddNotificationModal.svelte';
import Template from '../svelte/pages/settings/NotificationTemplateEditor.svelte';
import Logs from '../svelte/pages/settings/NotificationLogViewer.svelte';
import AddPrinter from '../svelte/pages/settings/VirtualPrinterAddDialog.svelte';
import Diagnostic from '../svelte/pages/settings/VirtualPrinterDiagnosticModal.svelte';
import Connection from '../svelte/pages/settings/ConnectionDiagnosticModal.svelte';
import QR from '../svelte/pages/settings/ApiKeyQRCodeModal.svelte';
import Revoke from '../svelte/pages/settings/ConfirmRevokeModal.svelte';
import Created from '../svelte/pages/settings/JustCreatedModal.svelte';
import Code from '../svelte/pages/settings/CodeInput.svelte';
import Targets from '../svelte/pages/settings/PreheatFilamentTargetsEditor.svelte';
import Device from '../svelte/pages/settings/DeviceCard.svelte';
import Ldap from '../svelte/pages/settings/LdapUserPicker.svelte';
import Cameras from '../svelte/pages/settings/MoonrakerCameraSettings.svelte';
import Sites from '../svelte/pages/settings/NetworkSitesPanel.svelte';
import SpoolBuddy from '../svelte/pages/settings/SpoolBuddySettings.svelte';
import Printers from '../svelte/pages/settings/VirtualPrinterList.svelte';
import TwoFactor from '../svelte/pages/settings/TwoFactorSettings.svelte';
import Wizard from '../svelte/pages/settings/TOTPSetupWizard.svelte';
import Endpoint from '../svelte/pages/settings/EndpointItem.svelte';
import Provider from '../svelte/pages/settings/ProviderForm.svelte';
import TokenTable from '../svelte/pages/settings/TokenTable.svelte';
import { navigate, startRouter } from '../svelte/router';
import { showToast } from '../svelte/toast.svelte';
import Group from '../svelte/pages/GroupEditPage.svelte';
import Runs from '../svelte/pages/PipelineRunsPage.svelte';
import Virtual from '../svelte/pages/settings/VirtualPrinterCard.svelte';
import Pipeline from '../svelte/pages/settings/PipelineRow.svelte';
import Backup from '../svelte/pages/settings/BackupCodesDisplay.svelte';
import AddLink from '../svelte/pages/settings/AddExternalLinkModal.svelte';
import Links from '../svelte/pages/settings/ExternalLinksSettings.svelte';
import Email from '../svelte/pages/settings/EmailSettings.svelte';
import OIDC from '../svelte/pages/settings/OIDCProviderSettings.svelte';
import ProviderCard from '../svelte/pages/settings/NotificationProviderCard.svelte';
import GithubBackup from '../svelte/pages/settings/GitHubBackupSettings.svelte';
import Tokens from '../svelte/pages/settings/CameraTokensSection.svelte';
import Users from '../svelte/pages/UsersPage.svelte';

const template = { event_type: 'event', name: 'Example', title_template: 'Title', body_template: 'Body' };
const token = { id: 1, name: 'Example', token: 'sample', expires_at: '2030-01-01T00:00:00Z' };
const plug = { id: 2, name: 'Test', plug_type: 'tasmota', ip_address: 'example.invalid', username: 'test', password: '********', printer_id: 1, auto_off_after_drying: true, off_delay_after_drying_minutes: 5 };
const settings = { currency: 'EUR', auto_archive: false, mqtt_broker: 'test', user_notifications_enabled: true };
const prefs = { notify_print_start: false, notify_print_complete: false, notify_print_failed: false, notify_print_stopped: false };
let component: ReturnType<typeof mount> | undefined;
const target = document.body;
function render(view: Component, props = {}) {
  component = mount(view, { target, props: { onClose: vi.fn(), ...props } });
  flushSync();
}
function element(selector: string) {
  const node = target.querySelector<HTMLInputElement>(selector);
  if (!node) throw new Error('Missing ' + selector);
  return node;
}
function button(pattern: RegExp) {
  const node = [...target.querySelectorAll('button')].find(b => pattern.test(b.textContent!.trim()));
  if (!node) throw new Error('Missing ' + pattern);
  return node;
}
function input(selector: string, value: string) {
  const node = element(selector);
  node.value = value;
  node.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  return node;
}
async function advance(ms = 0) {
  await vi.advanceTimersByTimeAsync(ms);
  flushSync();
}
let stopRouter: () => void;
beforeEach(() => {
  stopRouter = startRouter(); navigate('/settings');
  vi.useFakeTimers();
  vi.stubGlobal('fetch', vi.fn(async () => new Response('synthetic unavailable', { status: 503 })));
  auth.authEnabled = false;
  auth.user = null;
  vi.clearAllMocks();
  cache.setDefaultOptions({ queries: { retry: false, staleTime: Infinity } });
  cache.setQueryData(['settings'], settings);
  cache.setQueryData(['advancedAuthStatus'], { advanced_auth_enabled: true });
  cache.setQueryData(['printers'], []);
  cache.setQueryData(['smart-plugs'], []);
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.replaceChildren();
  stopRouter();
  cache.clear();
  Reflect.deleteProperty(navigator, 'clipboard');
  Reflect.deleteProperty(document, 'execCommand');
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

test.each([
  [AddPlug, {}], [AddProvider, {}], [Template, { template }], [Logs, {}],
  [AddPrinter, {}], [Diagnostic, { vpId: 1, vpName: 'Sample' }],
  [Connection, { printerId: 1, printerName: 'Sample' }],
  [QR, { apiKey: 'example', baseUrl: 'https://example.invalid' }],
  [Revoke, { token, onCancel: vi.fn() }], [Created, { token }],
] as const)('overlay %# takes and restores keyboard focus', async (view, props) => {
  const trigger = target.appendChild(document.createElement('button'));
  trigger.focus();
  render(view, props);
  const dialog = element('[role=dialog][aria-label]');
  expect(dialog.contains(document.activeElement)).toBe(true);
  await unmount(component!);
  component = undefined;
  expect(document.activeElement).toBe(trigger);
});

test.each([
  [Cameras, { printer: { id: 1 } }], [Sites, {}], [SpoolBuddy, {}], [Printers, {}],
  [Notifications, {}], [TwoFactor, {}], [Wizard, {}], [Logs, {}],
] as const)('failed initial request %# offers retry', async (view, props) => {
  render(view, props);
  await advance(5000);
  expect(button(/retry/i)).toBeEnabled();
});

test('connection test has no control fallback', () => {
  render(AddPlug, { plug: { ...plug, plug_type: 'rest', rest_on_url: 'https://example.invalid/on' } });
  expect(target.textContent).not.toMatch(/test connection/i);
});
test('connection test uses only a separate status URL', async () => {
  const request = vi.spyOn(api, 'testRESTConnection').mockResolvedValue({ success: true });
  const status = 'https://example.invalid/status';
  render(AddPlug, { plug: { ...plug, plug_type: 'rest', rest_on_url: 'https://example.invalid/on', rest_status_url: status } });
  button(/test connection/i).click();
  await advance();
  expect(request.mock.calls[0][0]).toBe(status);
});
test.each(['rest_headers', 'rest_status_url', 'rest_on_url', 'rest_off_url'])(
  'REST tests exclude masked %s and edits preserve the saved value',
  async field => {
    const save = vi.spyOn(api, 'updateSmartPlug').mockResolvedValue(plug);
    render(AddPlug, { plug: {
      ...plug, plug_type: 'rest', rest_on_url: 'https://example.invalid/on',
      rest_status_url: 'https://example.invalid/status', [field]: '********',
    } });
    expect(button(/test connection/i)).toBeDisabled();
    element('form').dispatchEvent(new Event('submit', { bubbles: true }));
    await advance();
    expect(save.mock.calls[0][1]).toMatchObject({ [field]: '********' });
  },
);
test('masked Tasmota passwords cannot be tested', () => {
  render(AddPlug, { plug });
  expect(button(/^test$/i)).toBeDisabled();
});
test('monitor-only plug discards hidden controls and invalidates the old printer', async () => {
  cache.setQueryData(['smartPlugByPrinter', 1], plug);
  const save = vi.spyOn(api, 'updateSmartPlug').mockResolvedValue(plug);
  render(AddPlug, { plug: { ...plug, plug_type: 'mqtt', schedule_enabled: true, schedule_on_time: '10:00', mqtt_power_topic: 'sample' } });
  flushSync();
  element('form').dispatchEvent(new Event('submit', { bubbles: true }));
  await advance();
  expect(save.mock.calls[0][1]).toMatchObject({ printer_id: null, schedule_enabled: false, schedule_on_time: null });
  expect(cache.getQueryState(['smartPlugByPrinter', 1])?.isInvalidated).toBe(true);
});
test('finished scan does not restart polling', async () => {
  vi.spyOn(api, 'startTasmotaScan').mockResolvedValue({});
  const poll = vi.spyOn(api, 'getTasmotaScanStatus').mockResolvedValue({ running: false, total: 1, scanned: 1 });
  vi.spyOn(api, 'getDiscoveredTasmotaDevices').mockResolvedValue([]);
  render(AddPlug);
  button(/discover|scan/i).click();
  await advance(1500);
  expect(poll).toHaveBeenCalledTimes(1);
});
test('admin link contains no credentials', () => {
  render(Plug, { plug });
  expect(element('a').getAttribute('href')).toBe('http://example.invalid/');
});
test('drying delay commits zero only after editing', async () => {
  const save = vi.spyOn(api, 'updateSmartPlug').mockResolvedValue(plug);
  render(Plug, { plug });
  button(/\+/).click();
  flushSync();
  const field = input('#settings-delay-after-drying-minutes-2', '0');
  await advance();
  expect(save).not.toHaveBeenCalled();
  field.dispatchEvent(new Event('change', { bubbles: true }));
  await advance();
  expect(save.mock.calls[0][1]).toEqual({ off_delay_after_drying_minutes: 0 });
});
test('blank preheat target does not stage zero', () => {
  const onChange = vi.fn();
  render(Targets, { value: '', onChange });
  input('input', '');
  expect(onChange).not.toHaveBeenCalled();
});
test('formatted paste is normalized before truncation', () => {
  const onChange = vi.fn();
  render(Code, { value: '', onChange });
  const node = element('input');
  const pasted = '123 4567';
  input('input', node.maxLength < 0 ? pasted : pasted.slice(0, node.maxLength));
  expect(node.value).toBe('123456');
  expect(onChange).toHaveBeenCalledWith(node.value);
});
test('malformed telemetry leaves the card usable', () => {
  render(Device, { device: { device_id: 'sample', system_stats: { cpu_temp_c: null, load_avg: ['oops'], memory: { percent: null }, disk: { percent: 5, used_gb: 'unknown' } } } });
  expect(target.textContent).not.toContain('NaN');
});
test('edited LDAP input immediately blocks provisioning', async () => {
  cache.setQueryData(['ldap-search', 'alice'], [{ dn: 'sample', username: 'alice' }]);
  render(Ldap, { onSuccess: vi.fn() });
  input('input', 'alice');
  await advance(301);
  element('li button').click();
  flushSync();
  const submit = [...target.querySelectorAll('button')].at(-1)!;
  expect(submit).toBeEnabled();
  input('input', 'another');
  expect(submit).toBeDisabled();
});
test('TOTP enrollment is local to the wizard', async () => {
  vi.spyOn(api, 'setupTOTP').mockResolvedValue({ secret: 'sample', qr_code_b64: 'AA' });
  render(Wizard);
  await advance();
  expect(element('img')).toBeVisible();
  expect(cache.getQueryData(['totp-setup'])).toBeUndefined();
});
test('token expires while viewing the table', async () => {
  vi.setSystemTime(new Date('2029-12-31T23:59:59Z'));
  render(TokenTable, { tokens: [token] });
  expect(target.textContent).not.toMatch(/expired/i);
  await advance(61000);
  expect(target.textContent).toMatch(/expired/i);
});
test('auto linking requires a verified email and switches have names', () => {
  render(Provider, { initial: { require_email_verified: false, email_claim: 'email' } });
  const switches = target.querySelectorAll('button[role=switch]');
  switches[2].click();
  flushSync();
  expect(switches[3]).toHaveAttribute('aria-checked', 'true');
  for (const toggle of switches) expect(toggle).toHaveAccessibleName();
});
test('notification draft survives a background refresh', () => {
  cache.setQueryData(['user-email-preferences'], prefs);
  render(Notifications);
  const toggle = element('[role=switch]');
  toggle.click();
  flushSync();
  cache.setQueryData(['user-email-preferences'], { ...prefs, notify_print_failed: true });
  flushSync();
  expect(toggle).toHaveAttribute('aria-checked', 'true');
});
test('API explorer accepts independent header, path and query values', async () => {
  const parameters = ['path', 'query', 'header'].map(location => ({ name: 'example', in: location, required: true }));
  render(Endpoint, { path: '/test/{example}', method: 'get', spec: { parameters }, schema: {}, apiKey: 'sample' });
  element('button').click();
  flushSync();
  for (const location of ['path', 'query', 'header']) input('[id$="-' + location + '-example"]', location);
  button(/execute/i).click();
  await advance();
  const [url, options] = vi.mocked(fetch).mock.calls[0];
  expect(String(url)).toContain('/test/path?example=query');
  expect(new Headers(options?.headers).get('example')).toBe('header');
  expect(options?.redirect).toBe('error');
});
test('API explorer ignores unsupported references', () => {
  render(Endpoint, { path: '/test', method: 'post', spec: { requestBody: { content: { 'application/json': { schema: { $ref: '#/missing/body' } } } } }, schema: {} });
  element('button').click();
  flushSync();
  expect(element('textarea')).toBeEnabled();
});
test('API explorer rejects external destinations', () => {
  render(Endpoint, { path: '//example.invalid/test', method: 'get', spec: {}, schema: {}, apiKey: 'sample' });
  element('button').click();
  flushSync();
  button(/execute/i).click();
  expect(fetch).not.toHaveBeenCalled();
});
test('settings save excludes untouched fields after refetch', async () => {
  const save = vi.spyOn(api, 'updateSettings').mockResolvedValue(settings);
  render(Settings);
  element('#settings-auto-archive').click();
  cache.setQueryData(['settings'], { ...settings, currency: 'USD' });
  flushSync();
  await advance(600);
  expect(save.mock.calls[0][0]).toEqual({ auto_archive: true });
  await advance(600);
  expect(save).toHaveBeenCalledTimes(1);
});
test('leaving during debounce flushes edits', async () => {
  const save = vi.spyOn(api, 'updateSettings').mockResolvedValue(settings);
  render(Settings);
  element('#settings-auto-archive').click();
  flushSync();
  await unmount(component!);
  component = undefined;
  await advance(600);
  expect(save.mock.calls[0]?.[0]).toEqual({ auto_archive: true });
});
test.each(['archive', 'library'])('%s purge age never submits partial input', async kind => {
  cache.setQueryData(['archive-purge-settings'], { enabled: true, days: 30, purge_stats: false });
  cache.setQueryData(['library-trash-settings'], { auto_purge_enabled: true, auto_purge_days: 30, retention_days: 30 });
  const save = vi.spyOn(api, kind === 'archive' ? 'updateArchivePurgeSettings' : 'updateLibraryTrashSettings').mockResolvedValue({});
  render(Settings);
  input('#settings-' + kind + '-auto-purge-days', '1');
  await advance();
  expect(save).not.toHaveBeenCalled();
  const field = input('#settings-' + kind + '-auto-purge-days', '18');
  field.dispatchEvent(new Event('change', { bubbles: true }));
  await advance();
  expect(save.mock.calls[0][0]).toMatchObject(kind === 'archive' ? { days: 18 } : { auto_purge_days: 18 });
});


vi.mock('../svelte/toast.svelte', () => ({ showToast: vi.fn() }));

test('missing group data blocks editing', async () => {
  navigate('/groups/2/edit');
  cache.setQueryData(['permissions'], { categories: [], all_permissions: [] });
  render(Group);
  await advance();
  expect(target.querySelector('#group-name')).toBeNull();
  expect(button(/retry/i)).toBeEnabled();
});

test('completed group save respects navigation away', async () => {
  navigate('/groups/new');
  cache.setQueryData(['permissions'], { categories: [], all_permissions: [] });
  const result = Promise.withResolvers();
  vi.spyOn(api, 'createGroup').mockReturnValue(result.promise);
  render(Group);
  input('#group-name', 'Test');
  button(/save|create/i).click();
  await advance();
  await unmount(component!);
  component = undefined;
  navigate('/queue');
  result.resolve({ id: 2 });
  await advance();
  expect(location.pathname).toBe('/queue');
});

test('history returns to first page when current page disappears', async () => {
  vi.spyOn(api, 'listSlicerPipelines').mockResolvedValue([]);
  vi.spyOn(api, 'getPrinters').mockResolvedValue([]);
  const runs = vi.spyOn(api, 'listAllPipelineRuns')
    .mockResolvedValueOnce({ runs: [], total: 26 })
    .mockResolvedValue({ runs: [], total: 1 });
  render(Runs);
  await advance();
  button(/next/i).click();
  await advance();
  expect(runs.mock.calls.map(([params]) => params.offset)).toEqual([0, 25, 0]);
});

test('default picker excludes inaccessible notifications', () => {
  render(Settings);
  expect(target.querySelector('#settings-default-view option[value="/notifications"]')).toBeNull();
});

test('history search anchor exists before backup logs arrive', () => {
  cache.setQueryData(['github-backup-config'], {});
  render(GithubBackup);
  expect(target.querySelector('#card-backup-history')).toBeTruthy();
});

test('clipboard failure never claims that recovery codes were saved', async () => {
  vi.stubGlobal('isSecureContext', true);
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: vi.fn().mockRejectedValue(new Error('denied')) },
  });
  render(Backup, { codes: ['sample'] });
  button(/copy/i).click();
  await advance();
  expect(target.textContent).not.toMatch(/copied/i);
  expect(target.textContent).toMatch(/manual/i);
});

test('token copy detects false fallback result', async () => {
  document.execCommand = () => false;
  render(Created, { token });
  button(/copy/i).click();
  await advance();
  expect(showToast).toHaveBeenLastCalledWith(expect.stringMatching(/manual/i), 'error');
});

test('editing SMTP disables the saved-settings test', () => {
  cache.setQueryData(['smtpSettings'], { smtp_host: 'first.invalid', smtp_port: 25 });
  render(Email);
  input('#smtp-host', 'next.invalid');
  expect(button(/send test|test saved/i)).toBeDisabled();
});

const link = { id: 4, name: 'Example', url: 'https://example.invalid' };
test('retrying failed icon upload uses the created link', async () => {
  const create = vi.spyOn(api, 'createExternalLink').mockResolvedValue(link);
  vi.spyOn(api, 'uploadExternalLinkIcon').mockRejectedValueOnce(new Error('upload failed')).mockResolvedValue(link);
  cache.setQueryData(['external-links'], []);
  render(AddLink);
  input('#external-link-name', link.name);
  input('#external-link-url', link.url);
  const file = element('input[type=file]');
  Object.defineProperty(file, 'files', { value: [new File(['test'], 'icon.png', { type: 'image/png' })] });
  file.dispatchEvent(new Event('change', { bubbles: true }));
  element('button[type=submit]').click();
  await advance();
  expect(target.textContent).toContain('upload failed');
  element('button[type=submit]').click();
  await advance();
  expect(create).toHaveBeenCalledTimes(1);
  expect(cache.getQueryState(['external-links'])?.isInvalidated).toBe(true);
});
test('editing link invalidates iframe destination', async () => {
  vi.spyOn(api, 'updateExternalLink').mockResolvedValue(link);
  cache.setQueryData(['external-link', String(link.id)], link);
  render(AddLink, { link });
  element('button[type=submit]').click();
  await advance();
  expect(cache.getQueryState(['external-link', String(link.id)])?.isInvalidated).toBe(true);
});
test('read-only user does not see link mutations', () => {
  auth.authEnabled = true;
  cache.setQueryData(['external-links'], [link]);
  render(Links);
  expect(target.textContent).not.toContain('Add Link');
  expect(target.querySelector('button[title="Edit"]')).toBeNull();
});
const provider = { id: 1, name: 'Test', provider_type: 'ntfy', config: { topic: 'example', auth_token: '********' } };
test('unchanged provider tests saved configuration', async () => {
  const saved = vi.spyOn(api, 'testNotificationProvider').mockResolvedValue({ success: true, message: 'confirmed' });
  render(AddProvider, { provider });
  button(/test configuration/i).click();
  await advance();
  expect(saved).toHaveBeenCalledWith(1);
});
test('stale provider test cannot validate another destination', async () => {
  const result = Promise.withResolvers();
  vi.spyOn(api, 'testNotificationConfig').mockReturnValue(result.promise);
  render(AddProvider, { provider });
  input('#notification-provider-ntfy-auth_token', 'sample');
  button(/test configuration/i).click();
  await advance();
  input('#notification-provider-ntfy-topic', 'changed');
  result.resolve({ success: true, message: 'obsolete' });
  await advance();
  expect(target.textContent).not.toContain('obsolete');
});
test('logs refresh updates counters too', async () => {
  vi.spyOn(api, 'getNotificationLogs').mockResolvedValue([]);
  vi.spyOn(api, 'getNotificationLogStats').mockResolvedValueOnce({ total: 5 }).mockResolvedValue({ total: 787 });
  render(Logs);
  await advance();
  button(/refresh/i).click();
  await advance();
  expect(target.textContent).toContain('787');
});
test('failed provider deletion leaves confirmation open', async () => {
  vi.spyOn(api, 'deleteNotificationProvider').mockRejectedValue(new Error('delete failed'));
  render(ProviderCard, { provider });
  button(/event settings/i).click(); flushSync();
  element('button[aria-label*="Delete"]').click();
  flushSync();
  button(/^delete$/i).click();
  await advance();
  expect(target.querySelector('[role=dialog]')).toBeTruthy();
  expect(showToast).toHaveBeenLastCalledWith('delete failed', 'error');
});
test('reset locks template submission', async () => {
  vi.spyOn(api, 'resetNotificationTemplate').mockReturnValue(new Promise(() => {}));
  render(Template, { template });
  input('textarea', 'changed');
  button(/reset/i).click();
  await advance();
  expect(button(/^save$/i)).toBeDisabled();
});
test('preview skips intermediate drafts', async () => {
  const preview = vi.spyOn(api, 'previewTemplate').mockResolvedValue({ title: 'Preview', body: 'Example' });
  render(Template, { template });
  input('textarea', 'one');
  await advance(50);
  input('textarea', 'two');
  await advance(500);
  expect(preview.mock.calls.map(([draft]) => draft.body_template)).toEqual(['two']);
});
test('manual camera save clears only submitted fields', async () => {
  const camera = { id: 2, name: 'Test', source: 'manual', camera_type: 'mjpeg' };
  const result = Promise.withResolvers();
  vi.spyOn(api, 'updatePrinterCamera').mockReturnValue(result.promise);
  cache.setQueryData(['printerCameras', 1, 'history'], [camera]);
  render(Cameras, { printer: { id: 1 } });
  input('details input', 'changed');
  element('details button').click();
  await advance();
  const url = input('details input:nth-of-type(2)', 'newer');
  result.resolve(camera);
  await advance();
  expect(element('details input').value).toBe('');
  expect(url.value).toBe('newer');
});
test('pipeline clear sends an empty model and failed edit remains open', async () => {
  const onSave = vi.fn(async () => false);
  const pipeline = { id: 1, name: 'Example', target_kind: 'specific_printer', filament_presets: [], printer_preset: {}, process_preset: {} };
  render(Pipeline, { pipeline, printers: [], onSave });
  element('button[aria-label="Rename"]').click();
  flushSync();
  element('button[aria-label="Save"]').click();
  await advance();
  expect(onSave.mock.calls[0][0].target_model_class).toBe('');
  expect(target.querySelector('input')).toBeTruthy();
});
test('virtual printer unchanged blur does not write or allow clearing target', async () => {
  cache.setQueryData(['printers'], [{ id: 1, name: 'Target' }]);
  const update = vi.spyOn(multiVirtualPrinterApi, 'update').mockResolvedValue({});
  render(Virtual, { printer: { id: 1, name: 'Test', target_printer_id: 1, mode: 'proxy' }, models: [] });
  flushSync();
  element('input[type=text]').dispatchEvent(new FocusEvent('blur'));
  await advance();
  expect(update).not.toHaveBeenCalled();
  expect(element('select:has(option[value="1"]) option[value=""]')).toBeDisabled();
});
test('OIDC toggle keeps editor and refreshed icon recovers', async () => {
  cache.setQueryData(['oidc-providers-all'], [{ id: 1, name: 'Test', is_enabled: true, icon_url: 'https://example.invalid', has_icon: true }]);
  vi.spyOn(api, 'updateOIDCProvider').mockResolvedValue({});
  vi.spyOn(api, 'refreshOIDCProviderIcon').mockResolvedValue({});
  render(OIDC);
  const icon = element('img');
  icon.dispatchEvent(new Event('error'));
  flushSync();
  element('[data-testid="refresh-icon-1"]').click();
  await advance();
  expect.soft(target.querySelector('img')?.src).toBeTruthy();
  expect.soft(target.querySelector('img')?.src).not.toBe(icon.src);
  element('[role=switch] + button').click();
  flushSync();
  input('input[id$="-name"]', 'unsaved');
  element('[role=switch]').click();
  await advance();
  expect(element('input[id$="-name"]').value).toBe('unsaved');
});

test('initial token snapshot cannot replace newer post-create list', async () => {
  const initial = Promise.withResolvers();
  vi.spyOn(api, 'listMyLongLivedCameraTokens').mockReturnValueOnce(initial.promise).mockResolvedValue([token]);
  vi.spyOn(api, 'createLongLivedCameraToken').mockResolvedValue(token);
  render(Tokens);
  input('input[type=text]', 'Example');
  element('button[type=submit]').click();
  await advance();
  expect(element('tbody').textContent).toContain(token.name);
  initial.resolve([]);
  await advance();
  expect(element('tbody').textContent).toContain(token.name);
});
test('provisioning invalidates eligible LDAP searches', async () => {
  cache.setQueryData(['ldap-search', 'alice'], [{ dn: 'sample', username: 'alice' }]);
  vi.spyOn(api, 'provisionLDAPUser').mockResolvedValue({ username: 'alice' });
  vi.spyOn(api, 'searchLDAPDirectory').mockResolvedValue([{ dn: 'sample', username: 'alice', already_provisioned: true }]);
  render(Ldap, { onSuccess: vi.fn() });
  input('input', 'alice');
  await advance(301);
  element('li button').click();
  flushSync();
  [...target.querySelectorAll('button')].at(-1)!.click();
  await advance();
  expect(cache.getQueryData(['ldap-search', 'alice'])[0].already_provisioned).toBe(true);
});
test('activation cannot dismiss before recovery codes arrive', async () => {
  cache.setQueryData(['2fa-status', undefined], { totp_enabled: false });
  vi.spyOn(api, 'setupTOTP').mockResolvedValue({ secret: 'sample', qr_code_b64: 'AA' });
  const activation = Promise.withResolvers();
  vi.spyOn(api, 'enableTOTP').mockReturnValue(activation.promise);
  render(TwoFactor);
  element('#card-2fa-totp button').click();
  await advance();
  button(/continue/i).click();
  flushSync();
  input('input[autocomplete=one-time-code]', '123456');
  button(/activate/i).click();
  await advance();
  element('#card-2fa-totp button').click();
  flushSync();
  activation.resolve({ backup_codes: ['recovery-example'] });
  await advance();
  expect(target.textContent).toContain('recovery-example');
});
test('plug summary and card share one status request', async () => {
  navigate('/settings?tab=plugs');
  cache.setQueryData(['smart-plugs'], [{ ...plug, enabled: true }]);
  const status = vi.spyOn(api, 'getSmartPlugStatus').mockResolvedValue({ reachable: true, energy: { power: 12 } });
  render(Settings);
  await advance();
  expect(status).toHaveBeenCalledTimes(1);
  navigate('/settings');
});

const account = { id: 2, username: 'operator', email: 'account@example.invalid', role: 'user' };
test('account readers have a readable table without mutation actions', () => {
  auth.authEnabled = true;
  auth.user = { id: 1, is_admin: false, permissions: ['users:read'] };
  cache.setQueryData(['users'], [account]);
  render(Users);
  expect(element('tbody')).toHaveTextContent('operator');
  expect(target.textContent).not.toMatch(/create user|edit|delete|reset password/i);
});
test('clearing an account email explicitly removes the recovery address', async () => {
  const update = vi.spyOn(api, 'updateUser').mockResolvedValue(account);
  cache.setQueryData(['users'], [account]);
  render(Users);
  button(/^edit$/i).click();
  flushSync();
  input('#settings-email', '');
  button(/save/i).click();
  await advance();
  expect(update.mock.calls[0][1].email).toBeNull();
});
test('second edit survives unmount while first is pending', async () => {
  const first = Promise.withResolvers();
  const update = vi.spyOn(api, 'updateSettings').mockReturnValueOnce(first.promise).mockResolvedValue(settings);
  render(Settings);
  element('#settings-auto-archive').click();
  flushSync();
  await advance(600);
  element('#settings-auto-archive').click();
  flushSync();
  await unmount(component!);
  component = undefined;
  first.resolve({ ...settings, auto_archive: true });
  await advance(600);
  expect(update.mock.calls.map(([fields]) => fields.auto_archive)).toEqual([true, false]);
});
test('HA test uses stored token for the saved URL only', () => {
  navigate('/settings?tab=network');
  cache.setQueryData(['settings'], { ...settings, ha_enabled: true, ha_url: 'https://example.invalid', ha_token: '', ha_token_set: true });
  render(Settings);
  const test = vi.spyOn(api, 'testHAConnection').mockResolvedValue({ success: true });
  button(/test connection/i).click();
  expect(test).toHaveBeenCalledWith('https://example.invalid', undefined);
  const field = [...target.querySelectorAll('input')].find((item) => item.value === 'https://example.invalid')!;
  input('#' + field.id, 'https://different.invalid');
  expect(target.textContent).not.toMatch(/test connection/i);
});
