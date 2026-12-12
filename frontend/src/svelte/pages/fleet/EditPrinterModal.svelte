<script lang="ts">
  import { backdrop } from './dom';

  const fieldId = $props.id();

  import { queryKeys } from '../../../api/queryKeys';
  import { isActivePrintState } from '../../../utils/printerState';
  import { AlertTriangle, Wrench } from '@lucide/svelte';
  import { api, type Printer, type PrinterCreate, type PrinterDiagnosticResult } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import DiagnosticChecklist from './DiagnosticChecklist.svelte';
  import { networkSiteHostname, networkSiteMoonrakerUrls } from '../../../utils/networkSites';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { onDestroy, untrack } from 'svelte';

  let {
    printer,
    onClose,
  }: {
    printer: Printer;
    onClose: () => void;
  } = $props();
  const networkSitesQuery = createQuery(() => ({
    queryKey: ['networkSites'],
    queryFn: api.getNetworkSites,
  }));
  const { data: networkSites = [], isPending: networkSitesLoading } = $derived(networkSitesQuery.current);
  const canSetOwner = $derived(hasPermission('archives:update_all') && hasPermission('users:read'));
  const usersQuery = createQuery(() => ({
    queryKey: ['users'],
    queryFn: api.getUsers,
    enabled: canSetOwner,
  }));
  const { data: users = [] } = $derived(usersQuery.current);
  let ownerId = $state.raw(untrack(() => (printer.owner_id ? String(printer.owner_id) : '')));
  let assignUnownedPrints = $state.raw(false);
  let networkSiteId = $state.raw(
    untrack(() => (printer.network_site_id ? String(printer.network_site_id) : '')),
  );
  let networkSiteLanIp = $state.raw(untrack(() => printer.network_site_lan_ip || ''));
  let networkSiteError = $state.raw('');
  const selectedNetworkSite = $derived(networkSites.find((site) => site.id === Number(networkSiteId)));
  const networkHost = $derived(
    selectedNetworkSite ? networkSiteHostname(selectedNetworkSite, networkSiteLanIp) : null,
  );
  let form = $state.raw(
    untrack(() => ({
      name: printer.name,
      ip_address: printer.ip_address,
      access_code: '',
      model: printer.model || '',
      location: printer.location || '',
      auto_archive: printer.auto_archive,
      is_active: printer.is_active,
      external_camera_url: printer.external_camera_url || '',
      external_camera_type: printer.external_camera_type || '',
      external_camera_enabled: printer.external_camera_enabled,
    })),
  );
  const isMoonraker = $derived(printer.provider === 'moonraker');
  let moonraker = $state.raw(
    untrack(() => ({
      base_url: printer.moonraker_config?.base_url || '',
      websocket_url_override: printer.moonraker_config?.websocket_url_override || '',
      api_key: '',
      authorization: '',
      tls_verify: printer.moonraker_config?.tls_verify ?? true,
      spoolman_accounting_owner:
        printer.moonraker_config?.spoolman_accounting_owner ?? ('moonraker' as 'layercove' | 'moonraker'),
      spoolman_spool_id: printer.moonraker_config?.spoolman_spool_id ?? (null as number | null),
    })),
  );
  let moonrakerPort = $state.raw(
    untrack(() => {
      try {
        return Number(new URL(printer.moonraker_config?.base_url || 'http://localhost:7125').port || 7125);
      } catch {
        return 7125;
      }
    }),
  );
  const spoolmanSpoolsQuery = createQuery(() => ({
    queryKey: ['spoolman-inventory-spools'],
    queryFn: () => api.getSpoolmanInventorySpools(false),
    enabled: isMoonraker,
  }));
  const { data: spoolmanSpools = [] } = $derived(spoolmanSpoolsQuery.current);
  const initialPort = untrack(() => moonrakerPort);
  const connectionChanged = $derived(
    moonraker.base_url !== (printer.moonraker_config?.base_url ?? '') ||
    moonraker.websocket_url_override !== (printer.moonraker_config?.websocket_url_override ?? '') ||
    moonraker.api_key !== '' || moonraker.authorization !== '' ||
    moonraker.tls_verify !== (printer.moonraker_config?.tls_verify ?? true) ||
    networkSiteId !== String(printer.network_site_id ?? '') ||
    networkSiteLanIp !== (printer.network_site_lan_ip ?? '') || moonrakerPort !== initialPort
  );
  let dismissed = false;
  onDestroy(() => { dismissed = true; });
  let connectionResult = $state.raw<string | null>(null);
  let checkingSave = $state.raw(false);
  let saveWarning = $state.raw<PrinterDiagnosticResult | null>(null);
  const updateMutation = createMutation({
    mutationFn: (data: Partial<PrinterCreate>) => api.updatePrinter(printer.id, data),
    onSuccess: (_printer, data) => {
      queryClient.invalidateQueries({
        queryKey: ['printers'],
      });
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      if (data.assign_unowned_prints) {
        for (const queryKey of [
          ['archives'],
          ['archivesSlim'],
          ['print-log'],
          ['failureAnalysis'],
          queryKeys.archiveStats(),
        ]) {
          queryClient.invalidateQueries({
            queryKey,
          });
        }
      }
      onClose();
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToUpdate'), 'error'),
  });
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape' && !confirmMidPrintSave) onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  let confirmMidPrintSave = $state.raw(false);
  const doSave = (confirmed = false) => {
    if (networkSiteId && !selectedNetworkSite) {
      networkSiteError = $t('common.error');
      return;
    }
    const liveStatus = queryClient.getQueryData<{
      state: string | null;
    }>(queryKeys.printerStatus(printer.id));
    if (
      !confirmed &&
      printer.is_active !== false &&
      form.is_active === false &&
      isActivePrintState(liveStatus?.state)
    ) {
      confirmMidPrintSave = true;
      return;
    }
    const data: Partial<PrinterCreate> = {
      name: form.name,
      model: isMoonraker ? form.model.trim() : form.model || undefined,
      location: form.location || undefined,
      auto_archive: form.auto_archive,
      is_active: form.is_active,
      external_camera_url: form.external_camera_url || undefined,
      external_camera_enabled: form.external_camera_enabled || false,
      external_camera_type: form.external_camera_enabled ? form.external_camera_type || 'mjpeg' : undefined,
      network_site_id: networkSiteId ? Number(networkSiteId) : null,
      network_site_lan_ip: networkSiteId ? networkSiteLanIp.trim() : null,
    };
    if (form.access_code) {
      data.access_code = form.access_code;
    }
    if (canSetOwner) {
      data.owner_id = ownerId ? Number(ownerId) : null;
      data.assign_unowned_prints = Boolean(ownerId) && assignUnownedPrints;
    }
    if (isMoonraker) {
      const siteUrls =
        selectedNetworkSite && networkHost
          ? networkSiteMoonrakerUrls(
              moonraker.base_url,
              moonraker.websocket_url_override,
              networkHost,
              moonrakerPort,
            )
          : null;
      delete data.ip_address;
      delete data.access_code;
      data.moonraker_config = {
        base_url: siteUrls?.baseUrl ?? moonraker.base_url.trim(),
        websocket_url_override:
          siteUrls?.websocketUrl ?? (moonraker.websocket_url_override.trim() || undefined),
        api_key: moonraker.api_key || undefined,
        authorization: moonraker.authorization || undefined,
        tls_verify: moonraker.tls_verify,
        spoolman_accounting_owner: moonraker.spoolman_accounting_owner,
        spoolman_spool_id:
          moonraker.spoolman_accounting_owner === 'layercove' ? moonraker.spoolman_spool_id : null,
      };
    } else {
      if (!networkSiteId) data.ip_address = form.ip_address ?? undefined;
    }
    updateMutation.mutate(data);
  };
  const testConnection = async () => {
    if (connectionChanged) return;
    connectionResult = null;
    try {
      const result = await api.testMoonrakerConnection(printer.id);
      connectionResult = result.message;
    } catch (error) {
      connectionResult = error instanceof Error ? error.message : $t('printers.moonrakerConnectionFailed');
    }
  };
  const handleSubmit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (checkingSave || updateMutation.isPending) return;
    if (networkSiteId && !selectedNetworkSite) {
      networkSiteError = $t('common.error');
      return;
    }
    if (selectedNetworkSite && !networkHost) {
      networkSiteError = $t('networkSites.invalidPrinterIp');
      return;
    }
    networkSiteError = '';
    if (isMoonraker) {
      doSave();
      return;
    }
    checkingSave = true;
    try {
      const result = await api.diagnoseConnection({
        ip_address: networkHost ?? form.ip_address?.trim() ?? '',
        serial_number: printer.serial_number ?? undefined,
        access_code: form.access_code || undefined,
      });
      if (result.checks.some((c) => c.status === 'fail')) {
        saveWarning = result;
        return;
      }
    } catch {
    } finally {
      checkingSave = false;
    }
    if (!dismissed) doSave();
  };
</script>

<div
  class="fixed inset-0 bg-black/50 flex items-start sm:items-center justify-center z-50 p-4 overflow-y-auto"
  use:backdrop={onClose}
>
  <Card
    class="w-full max-w-md my-auto max-h-[calc(100vh-2rem)] overflow-y-auto"
    onclick={(e: MouseEvent) => e.stopPropagation()}
  >
    <CardContent>
      <h2 class="text-xl font-semibold mb-4">{$t('printers.editPrinter')}</h2>
      <form onsubmit={handleSubmit} class="space-y-4">
        <div>
          <label for={fieldId + '-field-1'} class="block text-sm text-bambu-gray mb-1">
            {$t('printers.name')}
          </label>
          <input
            id={fieldId + '-field-1'}
            type="text"
            required
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            value={form.name}
            oninput={(e) =>
              (form = {
                ...form,
                name: e.currentTarget.value,
              })}
            placeholder={$t('printers.modal.myPrinter')}
          />
        </div>
        <div class="space-y-2">
          <label for="edit_network_site" class="block text-sm text-bambu-gray">
            {$t('networkSites.connection')}
          </label>
          <select
            id="edit_network_site"
            value={networkSiteId}
            onchange={(event) => {
              networkSiteId = event.currentTarget.value;
              networkSiteLanIp = '';
              networkSiteError = '';
            }}
            class="w-full rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
          >
            <option value="">{$t('networkSites.localDirect')}</option>
            {#each networkSites as site (site.id)}
              <option value={site.id}>{site.name} · {site.ipv4_cidr}</option>
            {/each}
          </select>
          {#if selectedNetworkSite}
            <input
              required
              aria-label={$t('networkSites.printerIp')}
              value={networkSiteLanIp}
              oninput={(event) => {
                networkSiteLanIp = event.currentTarget.value;
                networkSiteError = '';
              }}
              placeholder={selectedNetworkSite.ipv4_cidr.replace('.0/24', '.87')}
              class="w-full rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
            />
            {#if networkHost}<p class="text-xs text-bambu-gray">
                {$t('networkSites.targetPreview', {
                  host: networkHost,
                })}
              </p>{/if}
            {#if networkSiteError}<p class="text-xs text-red-400">{networkSiteError}</p>{/if}
            {#if isMoonraker}<input
                required
                aria-label={$t('networkSites.moonrakerPort')}
                type="number"
                min={1}
                max={65535}
                value={moonrakerPort}
                oninput={(event) => (moonrakerPort = Number(event.currentTarget.value))}
                class="w-full rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-3 py-2 text-white"
              />{/if}
          {/if}
        </div>
        {#if !isMoonraker && !selectedNetworkSite}<div>
            <label for={fieldId + '-field-2'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.ipAddress')}
            </label>
            <input
              id={fieldId + '-field-2'}
              type="text"
              required
              pattern="(\d&#123;1,3}(\.\d&#123;1,3})&#123;3}|[a-zA-Z0-9]([a-zA-Z0-9\-]&#123;0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9\-]&#123;0,61}[a-zA-Z0-9])?)*)"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.ip_address ?? ''}
              oninput={(e) =>
                (form = {
                  ...form,
                  ip_address: e.currentTarget.value,
                })}
              placeholder="192.168.1.100 or printer.local"
            />
          </div>{/if}
        {#if !isMoonraker}<div>
            <label for={fieldId + '-field-3'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.serialNumber')}
            </label>
            <input
              id={fieldId + '-field-3'}
              type="text"
              disabled
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray cursor-not-allowed"
              value={printer.serial_number ?? '—'}
            />
            <p class="text-xs text-bambu-gray mt-1">{$t('printers.serialCannotBeChanged')}</p>
          </div>{/if}
        {#if isMoonraker}
          {#if !selectedNetworkSite}<div>
              <label for="edit_moonraker_base_url" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerBaseUrl')}
              </label><input
                id="edit_moonraker_base_url"
                type="url"
                required
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
                value={moonraker.base_url}
                oninput={(e) =>
                  (moonraker = {
                    ...moonraker,
                    base_url: e.currentTarget.value,
                  })}
              />
            </div>{/if}
          <div>
            <label for="edit_moonraker_websocket_url" class="block text-sm text-bambu-gray mb-1">
              {$t('printers.moonrakerWebsocketUrl')}
            </label><input
              id="edit_moonraker_websocket_url"
              type="url"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
              value={moonraker.websocket_url_override}
              oninput={(e) =>
                (moonraker = {
                  ...moonraker,
                  websocket_url_override: e.currentTarget.value,
                })}
            />
          </div>
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label for="edit_moonraker_api_key" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerApiKey')}
              </label><input
                id="edit_moonraker_api_key"
                type="password"
                autocomplete="new-password"
                placeholder={printer.moonraker_config?.api_key_configured
                  ? $t('printers.moonrakerSecretRetained')
                  : ''}
                disabled={!!moonraker.authorization}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white disabled:opacity-50"
                value={moonraker.api_key}
                oninput={(e) =>
                  (moonraker = {
                    ...moonraker,
                    api_key: e.currentTarget.value,
                  })}
              />
            </div>
            <div>
              <label for="edit_moonraker_authorization" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerAuthorization')}
              </label><input
                id="edit_moonraker_authorization"
                type="password"
                autocomplete="new-password"
                placeholder={printer.moonraker_config?.authorization_configured
                  ? $t('printers.moonrakerSecretRetained')
                  : ''}
                disabled={!!moonraker.api_key}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white disabled:opacity-50"
                value={moonraker.authorization}
                oninput={(e) =>
                  (moonraker = {
                    ...moonraker,
                    authorization: e.currentTarget.value,
                  })}
              />
            </div>
          </div>
          <label for="edit_moonraker_tls_verify" class="flex items-center gap-2 text-sm text-bambu-gray">
            <input
              id="edit_moonraker_tls_verify"
              type="checkbox"
              checked={moonraker.tls_verify}
              onchange={(e) =>
                (moonraker = {
                  ...moonraker,
                  tls_verify: e.currentTarget.checked,
                })}
            />{$t('printers.moonrakerTlsVerify')}
          </label>
          <div class="space-y-2 rounded-lg border border-bambu-dark-tertiary p-3">
            <label for="edit_moonraker_spoolman_owner" class="block text-sm text-bambu-gray">
              Spoolman usage accounting
            </label>
            <select
              id="edit_moonraker_spoolman_owner"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
              value={moonraker.spoolman_accounting_owner}
              onchange={(e) =>
                (moonraker = {
                  ...moonraker,
                  spoolman_accounting_owner: e.currentTarget.value as 'layercove' | 'moonraker',
                })}
            >
              <option value="moonraker">Moonraker or another external integration</option>
              <option value="layercove">LayerCove</option>
            </select>
            {#if moonraker.spoolman_accounting_owner === 'layercove'}
              <p class="text-xs text-amber-400">
                Disable Moonraker-side Spoolman usage tracking to avoid duplicate consumption.
              </p>
              <select
                aria-label="Spoolman spool"
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
                value={moonraker.spoolman_spool_id ?? ''}
                onchange={(e) =>
                  (moonraker = {
                    ...moonraker,
                    spoolman_spool_id: e.currentTarget.value ? Number(e.currentTarget.value) : null,
                  })}
              >
                <option value="">Select the active spool</option>
                {#each spoolmanSpools as spool (spool.id)}
                  <option value={spool.id}>
                    {spool.brand ? `${spool.brand} ` : ''}{spool.material}{spool.color_name
                      ? ` — ${spool.color_name}`
                      : ''}
                  </option>
                {/each}
              </select>
            {/if}
          </div>
          <button
            type="button"
            disabled={connectionChanged}
            onclick={testConnection}
            class="w-full rounded-lg border border-bambu-dark-tertiary px-3 py-2 text-sm text-bambu-gray hover:text-white"
          >
            {$t('printers.moonrakerTestConnection')}
          </button>
          {#if connectionResult && !connectionChanged}<p role="status" class="text-sm text-bambu-gray">{connectionResult}</p>{/if}
          <label
            for="edit_moonraker_external_camera_enabled"
            class="flex items-center gap-2 text-sm text-bambu-gray"
          >
            <input
              id="edit_moonraker_external_camera_enabled"
              type="checkbox"
              checked={!!form.external_camera_enabled}
              onchange={(e) =>
                (form = {
                  ...form,
                  external_camera_enabled: e.currentTarget.checked,
                })}
            />{$t('printers.moonrakerExternalCamera')}
          </label>
          {#if form.external_camera_enabled}<input
              id="edit_moonraker_external_camera_url"
              type="url"
              aria-label={$t('printers.moonrakerExternalCameraUrl')}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
              value={form.external_camera_url || ''}
              oninput={(e) =>
                (form = {
                  ...form,
                  external_camera_url: e.currentTarget.value,
                })}
              placeholder="https://camera.local/stream"
            /><select
              id="edit_moonraker_external_camera_type"
              aria-label={$t('printers.moonrakerExternalCameraType')}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
              value={form.external_camera_type || 'mjpeg'}
              onchange={(e) =>
                (form = {
                  ...form,
                  external_camera_type: e.currentTarget.value,
                })}
            >
              <option value="mjpeg">MJPEG</option><option value="snapshot">Snapshot</option>
            </select>{/if}
        {/if}
        {#if !isMoonraker}<div>
            <label for={fieldId + '-field-4'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.accessCode')}
            </label>
            <input
              id={fieldId + '-field-4'}
              type="password"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.access_code}
              oninput={(e) =>
                (form = {
                  ...form,
                  access_code: e.currentTarget.value,
                })}
              placeholder={$t('printers.accessCodePlaceholder')}
            />
          </div>{/if}
        <div>
          <label for="edit_printer_model" class="block text-sm text-bambu-gray mb-1">
            {$t('printers.model')}
          </label>
          {#if isMoonraker}<input
              id="edit_printer_model"
              type="text"
              maxlength={50}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.model}
              oninput={(e) =>
                (form = {
                  ...form,
                  model: e.currentTarget.value,
                })}
            />{:else}<select
              id="edit_printer_model"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.model}
              onchange={(e) =>
                (form = {
                  ...form,
                  model: e.currentTarget.value,
                })}
            >
              <option value="">{$t('printers.modal.selectModel')}</option>
              <optgroup label="A1 Series">
                <option value="A1">A1</option>
                <option value="A1 Mini">A1 Mini</option>
              </optgroup>
              <optgroup label="A2 Series">
                <option value="A2L">A2L</option>
              </optgroup>
              <optgroup label="H2 Series">
                <option value="H2C">H2C</option>
                <option value="H2D">H2D</option>
                <option value="H2D Pro">H2D Pro</option>
                <option value="H2S">H2S</option>
              </optgroup>
              <optgroup label="P Series">
                <option value="P1P">P1P</option>
                <option value="P1S">P1S</option>
                <option value="P2S">P2S</option>
              </optgroup>
              <optgroup label="X1 Series">
                <option value="X1">X1</option>
                <option value="X1C">X1 Carbon</option>
                <option value="X1E">X1E</option>
              </optgroup>
              <optgroup label="X2 Series">
                <option value="X2D">X2D</option>
              </optgroup>
            </select>{/if}
        </div>
        <div>
          <label for={fieldId + '-field-5'} class="block text-sm text-bambu-gray mb-1">
            Location / Group
          </label>
          <input
            id={fieldId + '-field-5'}
            type="text"
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            value={form.location}
            oninput={(e) =>
              (form = {
                ...form,
                location: e.currentTarget.value,
              })}
            placeholder={$t('printers.modal.locationPlaceholder')}
          />
          <p class="text-xs text-bambu-gray mt-1">{$t('printers.locationHelp')}</p>
        </div>
        {#if canSetOwner}<div>
            <label for="edit_printer_owner" class="block text-sm text-bambu-gray mb-1">
              {$t('printers.modal.ownerLabel')}
            </label>
            <select
              id="edit_printer_owner"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={ownerId}
              onchange={(e) => (ownerId = e.currentTarget.value)}
            >
              <option value="">{$t('printers.modal.ownerNone')}</option>
              {#each users.filter((u) => u.is_active || u.id === printer.owner_id) as u (u.id)}
                <option value={String(u.id)}>{u.username}</option>
              {/each}
            </select>
            <p class="text-xs text-bambu-gray mt-1">{$t('printers.modal.ownerHelp')}</p>
            {#if ownerId}<div class="flex items-center gap-2 mt-2">
                <input
                  type="checkbox"
                  id="edit_assign_unowned_prints"
                  checked={assignUnownedPrints}
                  onchange={(e) => (assignUnownedPrints = e.currentTarget.checked)}
                  class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <label for="edit_assign_unowned_prints" class="text-sm text-bambu-gray">
                  {$t('printers.modal.assignUnownedPrints')}
                </label>
              </div>{/if}
          </div>{/if}
        <div class="flex items-center gap-2">
          <input
            type="checkbox"
            id="edit_auto_archive"
            checked={form.auto_archive}
            onchange={(e) =>
              (form = {
                ...form,
                auto_archive: e.currentTarget.checked,
              })}
            class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
          />
          <label for="edit_auto_archive" class="text-sm text-bambu-gray">
            {$t('printers.modal.autoArchiveLabel')}
          </label>
        </div>

        <div>
          <div class="flex items-center gap-2">
            <input
              type="checkbox"
              id="edit_maintenance_mode"
              checked={!form.is_active}
              onchange={(e) =>
                (form = {
                  ...form,
                  is_active: !e.currentTarget.checked,
                })}
              class="rounded border-bambu-dark-tertiary bg-bambu-dark text-amber-400 focus:ring-amber-400"
            />
            <label for="edit_maintenance_mode" class="text-sm text-bambu-gray flex items-center gap-1.5">
              <Wrench class="w-3.5 h-3.5 text-amber-600 dark:text-amber-400" />
              {$t('printers.maintenance.editFieldLabel')}
            </label>
          </div>
          <p class="text-xs text-bambu-gray/70 mt-1 ml-6">
            {$t('printers.maintenance.editFieldHelp')}
          </p>
        </div>
        {#if saveWarning}<div
            class="rounded-lg bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 p-3 space-y-3"
          >
            <div class="flex items-start gap-2">
              <AlertTriangle class="w-4 h-4 mt-0.5 flex-shrink-0 text-amber-600 dark:text-amber-400" />
              <p class="text-sm text-amber-700 dark:text-amber-300">{$t('printers.addPreflight.warning')}</p>
            </div>
            <DiagnosticChecklist result={saveWarning} />
            <div class="flex gap-3">
              <Button type="button" variant="secondary" onclick={() => (saveWarning = null)} class="flex-1">
                {$t('printers.addPreflight.back')}
              </Button>
              <Button
                type="button"
                onclick={() => doSave()}
                class="flex-1"
                disabled={updateMutation.isPending ||
                  networkSitesLoading ||
                  (!!networkSiteId && !selectedNetworkSite)}
              >
                {$t('printers.addPreflight.saveAnyway')}
              </Button>
            </div>
          </div>{:else}<div class="flex gap-3 pt-4">
            <Button type="button" variant="secondary" onclick={onClose} class="flex-1">
              {$t('common.cancel')}
            </Button>
            <Button
              type="submit"
              class="flex-1"
              disabled={updateMutation.isPending ||
                checkingSave ||
                networkSitesLoading ||
                (!!networkSiteId && !selectedNetworkSite)}
            >
              {checkingSave
                ? $t('printers.addPreflight.checking')
                : updateMutation.isPending
                  ? $t('common.saving')
                  : $t('printers.modal.saveChanges')}
            </Button>
          </div>{/if}
      </form>
    </CardContent>
  </Card>
</div>
{#if confirmMidPrintSave}<ConfirmModal
    title={$t('printers.maintenance.confirmMidPrintTitle')}
    message={$t('printers.maintenance.confirmMidPrintMessage', {
      name: printer.name,
    })}
    confirmText={$t('printers.maintenance.menuEnter')}
    variant="danger"
    onConfirm={() => {
      confirmMidPrintSave = false;
      doSave(true);
    }}
    onCancel={() => (confirmMidPrintSave = false)}
  />{/if}
