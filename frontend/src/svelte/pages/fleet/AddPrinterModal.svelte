<script lang="ts">
  import { backdrop } from './dom';

  const fieldId = $props.id();

  import { AlertTriangle, ChevronDown, Search, Loader2, Stethoscope } from '@lucide/svelte';
  import {
    api,
    discoveryApi,
    type PrinterCreate,
    type DiscoveredPrinter,
    type PrinterDiagnosticResult,
    type NetworkSiteInput,
  } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConnectionDiagnosticModal from './ConnectionDiagnosticModal.svelte';
  import DiagnosticChecklist from './DiagnosticChecklist.svelte';
  import { networkSiteHostname, networkSiteMoonrakerUrls } from '../../../utils/networkSites';
  import { mapModelCode } from './PrintersPageData';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { untrack, onMount, onDestroy } from 'svelte';

  let {
    onClose,
    onAdd,
    existingSerials,
  }: {
    onClose: () => void;
    onAdd: (data: PrinterCreate) => void;
    existingSerials: string[];
  } = $props();
  const authEnabled = $derived(auth.authEnabled);
  let form = $state.raw<PrinterCreate>({
    name: '',
    provider: 'bambu',
    serial_number: '',
    ip_address: '',
    access_code: '',
    model: '',
    location: '',
    auto_archive: true,
  });
  let moonraker = $state.raw({
    base_url: '',
    websocket_url_override: '',
    api_key: '',
    authorization: '',
    tls_verify: true,
  });
  let networkSiteId = $state.raw('');
  let networkSiteLanIp = $state.raw('');
  let networkSiteError = $state.raw('');
  let moonrakerPort = $state.raw(7125);
  let showNewSite = $state.raw(false);
  let newSite = $state.raw<NetworkSiteInput>({
    name: '',
    site_number: 1,
    ipv4_cidr: '',
  });
  const networkSitesQuery = createQuery(() => ({
    queryKey: ['networkSites'],
    queryFn: api.getNetworkSites,
  }));
  const { data: networkSites = [] } = $derived(networkSitesQuery.current);
  const selectedNetworkSite = $derived(networkSites.find((site) => site.id === Number(networkSiteId)));
  const networkHost = $derived(
    selectedNetworkSite ? networkSiteHostname(selectedNetworkSite, networkSiteLanIp) : null,
  );
  const canCreateSite = $derived(!authEnabled || hasPermission('printers:create'));
  const createSiteMutation = createMutation({
    mutationFn: api.createNetworkSite,
    onSuccess: (site) => {
      queryClient.invalidateQueries({
        queryKey: ['networkSites'],
      });
      networkSiteId = String(site.id);
      showNewSite = false;
      newSite = {
        name: '',
        site_number: 1,
        ipv4_cidr: '',
      };
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const isMoonraker = $derived(form.provider === 'moonraker');
  let discovering = $state.raw(false);
  let discovered = $state.raw<DiscoveredPrinter[]>([]);
  let discoveryError = $state.raw('');
  let hasScanned = $state.raw(false);
  let isDocker = $state.raw(false);
  let detectedSubnets = $state.raw<string[]>([]);
  let subnet = $state.raw('');
  let customSubnet = $state.raw('');
  let useCustomSubnet = $state.raw(false);
  const wantsSubnetScan = $derived(
    useCustomSubnet || (!!subnet.trim() && (isDocker || detectedSubnets.length !== 1)),
  );
  let scanProgress = $state.raw({
    scanned: 0,
    total: 0,
  });
  let showDiagnostic = $state.raw(false);
  let checkingSave = $state.raw(false);
  let saveWarning = $state.raw<PrinterDiagnosticResult | null>(null);
  onMount(() => {
    discoveryApi
      .getInfo()
      .then((info) => {
        isDocker = info.is_docker;
        if (info.subnets.length > 0) {
          detectedSubnets = info.subnets;
          subnet = info.subnets[0];
        }
      })
      .catch(() => {});
    try {
      const saved = localStorage.getItem('bambuddy.discovery.customSubnet');
      if (saved) customSubnet = saved;
    } catch {}
  });
  const newPrinters = $derived(discovered.filter((p) => !existingSerials.includes(p.serial)));
  const buildPrinterData = (): PrinterCreate => {
    const siteFields = selectedNetworkSite
      ? {
          network_site_id: selectedNetworkSite.id,
          network_site_lan_ip: networkSiteLanIp.trim(),
        }
      : {};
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
      return {
        name: form.name,
        provider: 'moonraker',
        model: form.model || undefined,
        location: form.location || undefined,
        auto_archive: form.auto_archive,
        external_camera_url: form.external_camera_url || undefined,
        external_camera_type: form.external_camera_type || undefined,
        external_camera_enabled: form.external_camera_enabled || false,
        ...siteFields,
        moonraker_config: {
          base_url: siteUrls?.baseUrl ?? moonraker.base_url.trim(),
          websocket_url_override:
            siteUrls?.websocketUrl ?? (moonraker.websocket_url_override.trim() || undefined),
          api_key: moonraker.api_key || undefined,
          authorization: moonraker.authorization || undefined,
          tls_verify: moonraker.tls_verify,
        },
      };
    }
    const data: PrinterCreate = {
      ...form,
      ...siteFields,
    };
    if (selectedNetworkSite) delete data.ip_address;
    return data;
  };
  const handleAddSubmit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (destroyed || checkingSave) return;
    if (selectedNetworkSite && !networkHost) {
      networkSiteError = $t('networkSites.invalidPrinterIp');
      return;
    }
    networkSiteError = '';
    const data = buildPrinterData();
    if (isMoonraker) {
      onAdd(data);
      return;
    }
    checkingSave = true;
    try {
      const result = await api.diagnoseConnection({
        ip_address: networkHost ?? form.ip_address?.trim() ?? '',
        serial_number: form.serial_number?.trim() || undefined,
        access_code: form.access_code || undefined,
      });
      if (destroyed) return;
      if (result.checks.some((c) => c.status === 'fail')) {
        saveWarning = result;
        return;
      }
    } catch {
    } finally {
      checkingSave = false;
    }
    if (!destroyed) onAdd(data);
  };
  let scanTimer: number | undefined;
  let activeScan: 'subnet' | 'discovery' | undefined;
  let destroyed = false;

  function stopScan() {
    clearTimeout(scanTimer);
    const kind = activeScan;
    activeScan = undefined;
    if (kind === 'subnet') return discoveryApi.stopSubnetScan();
    if (kind === 'discovery') return discoveryApi.stopDiscovery();
  }

  onDestroy(() => {
    destroyed = true;
    void stopScan()?.catch(() => {});
  });

  async function startDiscovery() {
    if (discovering) return;
    discoveryError = '';
    discovered = [];
    discovering = true;
    hasScanned = false;
    scanProgress = { scanned: 0, total: 0 };
    const scanCidr = useCustomSubnet ? customSubnet.trim() : subnet;
    if (useCustomSubnet) {
      try {
        localStorage.setItem('bambuddy.discovery.customSubnet', scanCidr);
      } catch {}
    }
    try {
      if (wantsSubnetScan) await discoveryApi.startSubnetScan(scanCidr);
      else await discoveryApi.startDiscovery(10);
      activeScan = wantsSubnetScan ? 'subnet' : 'discovery';
      if (destroyed) {
        await stopScan();
        return;
      }
    } catch (error) {
      discoveryError = error instanceof Error ? error.message : $t('printers.discovery.failedToStart');
      discovering = false;
      hasScanned = true;
      return;
    }
    // Allow for the worker's bounded pickup delay as well as the listening window.
    const deadline = Date.now() + 45_000;
    const delay = wantsSubnetScan ? 500 : 1000;
    let failures = 0;
    async function poll() {
      if (destroyed) return;
      let done = false;
      try {
        const status = wantsSubnetScan
          ? await discoveryApi.getScanStatus()
          : await discoveryApi.getStatus();
        if (destroyed) return;
        if ('scanned' in status && 'total' in status) {
          scanProgress = { scanned: Number(status.scanned), total: Number(status.total) };
        }
        done = !status.running;
        if (done) activeScan = undefined;
        if (status.error) throw new Error(status.error);
        if (!done && Date.now() >= deadline) {
          done = true;
          throw new Error($t('printers.discovery.failedToStart'));
        }
        discovered = await discoveryApi.getDiscoveredPrinters();
        failures = 0;
      } catch (error) {
        if (done || ++failures >= 3) {
          done = true;
          discoveryError = error instanceof Error ? error.message : $t('printers.discovery.failedToStart');
          await stopScan()?.catch(() => {});
        }
      }
      if (destroyed) return;
      if (done) {
        discovering = false;
        hasScanned = true;
      } else {
        scanTimer = window.setTimeout(poll, delay);
      }
    }
    scanTimer = window.setTimeout(poll, delay);
  }
  const selectPrinter = (printer: DiscoveredPrinter) => {
    const serialNumber = printer.serial.startsWith('unknown-') ? '' : printer.serial;
    form = {
      ...form,
      name: printer.name || '',
      serial_number: serialNumber,
      ip_address: printer.ip_address,
      model: mapModelCode(printer.model),
    };
    discovered = [];
  };

  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape' && !showDiagnostic) onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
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
      <h2 class="text-xl font-semibold mb-4">{$t('printers.addPrinter')}</h2>

      {#if !isMoonraker}
        <div class="mb-4 pb-4 border-b border-bambu-dark-tertiary">
          <div class="mb-3">
            <label for={fieldId + '-field-1'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.discovery.subnetToScan')}
            </label>
            {#if detectedSubnets.length > 0}<select
                id={fieldId + '-field-1'}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                value={useCustomSubnet ? '__custom__' : subnet}
                onchange={(e) => {
                  if (e.currentTarget.value === '__custom__') {
                    useCustomSubnet = true;
                  } else {
                    useCustomSubnet = false;
                    subnet = e.currentTarget.value;
                  }
                }}
                disabled={discovering}
              >
                {#each detectedSubnets as s (s)}
                  <option value={s}>{s}</option>
                {/each}
                <option value="__custom__">{$t('printers.discovery.customSubnetOption')}</option>
              </select>{:else}<input
                id={fieldId + '-field-1'}
                type="text"
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                value={subnet}
                oninput={(e) => (subnet = e.currentTarget.value)}
                placeholder="192.168.1.0/24"
                disabled={discovering}
              />{/if}
            {#if useCustomSubnet}<input
                type="text"
                aria-label={$t('printers.discovery.customSubnetLabel')}
                class="mt-2 w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm"
                value={customSubnet}
                oninput={(e) => (customSubnet = e.currentTarget.value)}
                placeholder="10.1.1.0/24"
                disabled={discovering}
              />{/if}
            <p class="mt-1 text-xs text-bambu-gray">
              {isDocker ? $t('printers.discovery.dockerNote') : $t('printers.discovery.customSubnetNote')}
            </p>
          </div>

          <Button
            type="button"
            variant="secondary"
            onclick={startDiscovery}
            disabled={discovering}
            class="w-full"
          >
            {#if discovering}
              <Loader2 class="w-4 h-4 animate-spin" />
              {wantsSubnetScan && scanProgress.total > 0
                ? $t('printers.discovery.scanProgress', {
                    scanned: scanProgress.scanned,
                    total: scanProgress.total,
                  })
                : $t('printers.discovery.scanning')}
            {:else}
              <Search class="w-4 h-4" />
              {wantsSubnetScan
                ? $t('printers.discovery.scanSubnet')
                : $t('printers.discovery.discoverNetwork')}
            {/if}
          </Button>

          {#if discoveryError}<div class="mt-2 text-sm text-red-700 dark:text-red-400">
              {discoveryError}
            </div>{/if}

          {#if newPrinters.length > 0}<div class="mt-3 space-y-2 max-h-40 overflow-y-auto">
              {#each newPrinters as printer (printer.serial)}
                <button
                  type="button"
                  class="w-full text-left flex items-center justify-between p-2 bg-bambu-dark rounded-lg hover:bg-bambu-dark-secondary cursor-pointer transition-colors"
                  onclick={() => selectPrinter(printer)}
                >
                  <div class="min-w-0 flex-1">
                    <p class="font-medium text-white text-sm truncate">
                      {printer.name || printer.serial}
                    </p>
                    <p class="text-xs text-bambu-gray truncate">
                      {mapModelCode(printer.model) || $t('printers.discovery.unknown')} • {printer.ip_address}
                      {#if printer.serial.startsWith('unknown-')}<span class="text-yellow-500">
                          • {$t('printers.discovery.serialRequired')}
                        </span>{/if}
                    </p>
                  </div>
                  <ChevronDown class="w-4 h-4 text-bambu-gray -rotate-90 flex-shrink-0 ml-2" />
                </button>
              {/each}
            </div>{/if}

          {#if discovering}<p class="mt-2 text-sm text-bambu-gray text-center">
              {wantsSubnetScan
                ? $t('printers.discovery.scanningSubnet')
                : $t('printers.discovery.scanningNetwork')}
            </p>{/if}

          {#if hasScanned && !discovering && !discoveryError && discovered.length === 0}<p
              class="mt-2 text-sm text-bambu-gray text-center"
            >
              {wantsSubnetScan
                ? $t('printers.discovery.noPrintersFoundSubnet')
                : $t('printers.discovery.noPrintersFoundNetwork')}
            </p>{/if}

          {#if hasScanned && !discovering && discovered.length > 0 && newPrinters.length === 0}<p
              class="mt-2 text-sm text-bambu-gray text-center"
            >
              {$t('printers.discovery.allConfigured')}
            </p>{/if}
        </div>
      {/if}
      <form onsubmit={handleAddSubmit} class="space-y-4">
        <fieldset>
          <legend class="block text-sm text-bambu-gray mb-1">{$t('printers.provider')}</legend>
          <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {#each ['bambu', 'moonraker'] as const as provider (provider)}
              <label
                class="flex min-h-11 items-center gap-2 rounded-lg border border-bambu-dark-tertiary px-3 py-2 text-sm text-white"
              >
                <input
                  type="radio"
                  name="provider"
                  value={provider}
                  checked={form.provider === provider}
                  onchange={() =>
                    (form = {
                      ...form,
                      provider,
                      serial_number: '',
                      ip_address: '',
                      access_code: '',
                    })}
                />
                {provider === 'bambu' ? 'Bambu Lab' : 'Moonraker / Klipper'}
              </label>
            {/each}
          </div>
        </fieldset>
        <div>
          <label for={fieldId + '-field-2'} class="block text-sm text-bambu-gray mb-1">
            {$t('printers.name')}
          </label>
          <input
            id={fieldId + '-field-2'}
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
          <label for="add_network_site" class="block text-sm text-bambu-gray">
            {$t('networkSites.connection')}
          </label>
          <select
            id="add_network_site"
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
          {#if canCreateSite}<button
              type="button"
              class="text-xs text-bambu-green hover:underline"
              onclick={() => (showNewSite = !showNewSite)}
            >
              {$t('networkSites.createHere')}
            </button>{/if}
          {#if showNewSite}<div
              class="grid grid-cols-1 gap-2 rounded-lg border border-bambu-dark-tertiary p-2 sm:grid-cols-3"
            >
              <input
                aria-label={$t('networkSites.name')}
                value={newSite.name}
                oninput={(event) =>
                  (newSite = {
                    ...newSite,
                    name: event.currentTarget.value,
                  })}
                placeholder={$t('networkSites.namePlaceholder')}
                class="rounded bg-bambu-dark px-2 py-1 text-white"
              />
              <input
                aria-label={$t('networkSites.siteNumber')}
                type="number"
                min={1}
                max={65535}
                value={newSite.site_number}
                oninput={(event) =>
                  (newSite = {
                    ...newSite,
                    site_number: Number(event.currentTarget.value),
                  })}
                class="rounded bg-bambu-dark px-2 py-1 text-white"
              />
              <input
                aria-label={$t('networkSites.subnet')}
                value={newSite.ipv4_cidr}
                oninput={(event) =>
                  (newSite = {
                    ...newSite,
                    ipv4_cidr: event.currentTarget.value,
                  })}
                placeholder="192.168.1.0/24"
                class="rounded bg-bambu-dark px-2 py-1 text-white"
              />
              <Button
                type="button"
                size="sm"
                disabled={createSiteMutation.isPending || !newSite.name || !newSite.ipv4_cidr}
                onclick={() => createSiteMutation.mutate(newSite)}
              >
                {$t('common.add')}
              </Button>
            </div>{/if}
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
            <label for={fieldId + '-field-3'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.ipAddress')}
            </label>
            <input
              id={fieldId + '-field-3'}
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
            <label for={fieldId + '-field-4'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.serialNumber')}
            </label>
            <input
              id={fieldId + '-field-4'}
              type="text"
              required
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.serial_number ?? ''}
              oninput={(e) =>
                (form = {
                  ...form,
                  serial_number: e.currentTarget.value,
                })}
              placeholder="01P00A000000000"
            />
          </div>{/if}
        {#if isMoonraker}
          {#if !selectedNetworkSite}<div>
              <label for="add_moonraker_base_url" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerBaseUrl')}
              </label>
              <input
                id="add_moonraker_base_url"
                type="url"
                required
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
                value={moonraker.base_url}
                oninput={(e) =>
                  (moonraker = {
                    ...moonraker,
                    base_url: e.currentTarget.value,
                  })}
                placeholder="https://klipper.local:7125"
              />
            </div>{/if}
          <div>
            <label for="add_moonraker_websocket_url" class="block text-sm text-bambu-gray mb-1">
              {$t('printers.moonrakerWebsocketUrl')}
            </label>
            <input
              id="add_moonraker_websocket_url"
              type="url"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white"
              value={moonraker.websocket_url_override}
              oninput={(e) =>
                (moonraker = {
                  ...moonraker,
                  websocket_url_override: e.currentTarget.value,
                })}
              placeholder="wss://klipper.local/websocket"
            />
          </div>
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label for="add_moonraker_api_key" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerApiKey')}
              </label>
              <input
                id="add_moonraker_api_key"
                type="password"
                autocomplete="new-password"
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
              <label for="add_moonraker_authorization" class="block text-sm text-bambu-gray mb-1">
                {$t('printers.moonrakerAuthorization')}
              </label>
              <input
                id="add_moonraker_authorization"
                type="password"
                autocomplete="new-password"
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
          <label for="add_moonraker_tls_verify" class="flex items-center gap-2 text-sm text-bambu-gray">
            <input
              id="add_moonraker_tls_verify"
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
            <label
              for="add_moonraker_external_camera_enabled"
              class="flex items-center gap-2 text-sm text-bambu-gray"
            >
              <input
                id="add_moonraker_external_camera_enabled"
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
                id="add_moonraker_external_camera_url"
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
                id="add_moonraker_external_camera_type"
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
          </div>
        {/if}
        {#if !isMoonraker}<div>
            <label for={fieldId + '-field-5'} class="block text-sm text-bambu-gray mb-1">
              {$t('printers.accessCode')}
            </label>
            <input
              id={fieldId + '-field-5'}
              type="password"
              required
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              value={form.access_code}
              oninput={(e) =>
                (form = {
                  ...form,
                  access_code: e.currentTarget.value,
                })}
              placeholder={$t('printers.modal.fromPrinterSettings')}
            />
          </div>{/if}
        <div>
          <label for={fieldId + '-field-6'} class="block text-sm text-bambu-gray mb-1">
            {$t('printers.modal.modelOptional')}
          </label>
          <select
            id={fieldId + '-field-6'}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            value={form.model || ''}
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
          </select>
        </div>
        <div>
          <label for={fieldId + '-field-7'} class="block text-sm text-bambu-gray mb-1">
            {$t('printers.modal.locationGroup')}
          </label>
          <input
            id={fieldId + '-field-7'}
            type="text"
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            value={form.location || ''}
            oninput={(e) =>
              (form = {
                ...form,
                location: e.currentTarget.value,
              })}
            placeholder={$t('printers.modal.locationPlaceholder')}
          />
          <p class="text-xs text-bambu-gray mt-1">{$t('printers.locationHelp')}</p>
        </div>
        <div class="flex items-center gap-2">
          <input
            type="checkbox"
            id="auto_archive"
            checked={form.auto_archive}
            onchange={(e) =>
              (form = {
                ...form,
                auto_archive: e.currentTarget.checked,
              })}
            class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
          />
          <label for="auto_archive" class="text-sm text-bambu-gray">
            {$t('printers.modal.autoArchiveLabel')}
          </label>
        </div>
        {#if !isMoonraker}<button
            type="button"
            onclick={() => (showDiagnostic = true)}
            disabled={!(networkHost || form.ip_address?.trim())}
            class="w-full flex items-center justify-center gap-2 px-3 py-2 text-sm text-bambu-gray hover:text-white disabled:opacity-40 disabled:cursor-not-allowed border border-bambu-dark-tertiary rounded-lg transition-colors"
          >
            <Stethoscope class="w-4 h-4" />
            {$t('diagnostic.runButton')}
          </button>{/if}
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
              <Button type="button" onclick={() => onAdd(buildPrinterData())} class="flex-1">
                {$t('printers.addPreflight.saveAnyway')}
              </Button>
            </div>
          </div>{:else}<div class="flex gap-3 pt-2">
            <Button type="button" variant="secondary" onclick={onClose} class="flex-1">
              {$t('common.cancel')}
            </Button>
            <Button type="submit" disabled={checkingSave} class="flex-1">
              {checkingSave ? $t('printers.addPreflight.checking') : $t('printers.addPrinter')}
            </Button>
          </div>{/if}
      </form>
    </CardContent>
  </Card>
</div>
{#if !isMoonraker && showDiagnostic}<ConnectionDiagnosticModal
    connection={{
      ip_address: networkHost ?? form.ip_address?.trim() ?? '',
      serial_number: form.serial_number?.trim() || undefined,
      access_code: form.access_code || undefined,
    }}
    printerName={form.name || null}
    onClose={() => (showDiagnostic = false)}
  />{/if}
