<script lang="ts">
  import Modal from '../../Modal.svelte';
  import {
    X,
    Save,
    Loader2,
    Wifi,
    WifiOff,
    CheckCircle,
    Bell,
    Clock,
    LayoutGrid,
    Search,
    Plug,
    Power,
    Home,
    Radio,
    Eye,
    Globe,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import {
    type SmartPlug,
    type SmartPlugCreate,
    type SmartPlugUpdate,
    type DiscoveredTasmotaDevice,
  } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { onMount, untrack } from 'svelte';
  import { t } from '../../i18n';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface AddSmartPlugModalProps {
    plug?: SmartPlug | null;
    onClose: () => void;
  }

  let { plug, onClose }: AddSmartPlugModalProps = $props();

  const isEditing = $derived(!!plug);

  // Plug type selection
  let plugType = $state.raw<'tasmota' | 'homeassistant' | 'mqtt' | 'rest'>(
    untrack(() => plug?.plug_type || 'tasmota'),
  );

  let name = $state(untrack(() => plug?.name || ''));

  // Tasmota fields
  let ipAddress = $state(untrack(() => plug?.ip_address || ''));

  let username = $state(untrack(() => plug?.username || ''));

  let password = $state(untrack(() => plug?.password || ''));

  // Home Assistant fields
  let haEntityId = $state(untrack(() => plug?.ha_entity_id || ''));

  // MQTT fields - Power
  let mqttPowerTopic = $state(untrack(() => plug?.mqtt_power_topic || plug?.mqtt_topic || ''));

  let mqttPowerPath = $state(untrack(() => plug?.mqtt_power_path || ''));

  let mqttPowerMultiplier = $state<string>(
    untrack(() => (plug?.mqtt_power_multiplier ?? plug?.mqtt_multiplier ?? 1).toString()),
  );

  // MQTT fields - Energy
  let mqttEnergyTopic = $state(untrack(() => plug?.mqtt_energy_topic || ''));

  let mqttEnergyPath = $state(untrack(() => plug?.mqtt_energy_path || ''));

  let mqttEnergyMultiplier = $state<string>(untrack(() => (plug?.mqtt_energy_multiplier ?? 1).toString()));

  // MQTT fields - State
  let mqttStateTopic = $state(untrack(() => plug?.mqtt_state_topic || ''));

  let mqttStatePath = $state(untrack(() => plug?.mqtt_state_path || ''));

  let mqttStateOnValue = $state(untrack(() => plug?.mqtt_state_on_value || ''));

  // REST fields
  let restOnUrl = $state(untrack(() => plug?.rest_on_url || ''));

  let restOnBody = $state(untrack(() => plug?.rest_on_body || ''));

  let restOffUrl = $state(untrack(() => plug?.rest_off_url || ''));

  let restOffBody = $state(untrack(() => plug?.rest_off_body || ''));

  let restMethod = $state(untrack(() => plug?.rest_method || 'POST'));

  let restHeaders = $state(untrack(() => plug?.rest_headers || ''));

  let restStatusUrl = $state(untrack(() => plug?.rest_status_url || ''));

  const maskedRest = $derived(
    [restStatusUrl, restHeaders, restOnUrl, restOffUrl].some(value => value.trim() === '********'),
  );
  let restStatusPath = $state(untrack(() => plug?.rest_status_path || ''));

  let restStatusOnValue = $state(untrack(() => plug?.rest_status_on_value || ''));

  let restPowerUrl = $state(untrack(() => plug?.rest_power_url || ''));

  let restPowerPath = $state(untrack(() => plug?.rest_power_path || ''));

  let restPowerMultiplier = $state<string>(untrack(() => (plug?.rest_power_multiplier ?? 1).toString()));

  let restEnergyUrl = $state(untrack(() => plug?.rest_energy_url || ''));

  let restEnergyPath = $state(untrack(() => plug?.rest_energy_path || ''));

  let restEnergyMultiplier = $state<string>(untrack(() => (plug?.rest_energy_multiplier ?? 1).toString()));

  // HA energy sensor entities (optional)
  let haPowerEntity = $state(untrack(() => plug?.ha_power_entity || ''));

  let haEnergyTodayEntity = $state(untrack(() => plug?.ha_energy_today_entity || ''));

  let haEnergyTotalEntity = $state(untrack(() => plug?.ha_energy_total_entity || ''));

  // HA entity search
  let haEntitySearch = $state('');

  let debouncedSearch = $state('');

  let isEntityDropdownOpen = $state(false);

  let entityDropdownRef = $state<HTMLDivElement | null>(null);

  // Energy sensor search states
  let powerSensorSearch = $state('');

  let isPowerDropdownOpen = $state(false);

  let powerDropdownRef = $state<HTMLDivElement | null>(null);

  let energyTodaySearch = $state('');

  let isEnergyTodayDropdownOpen = $state(false);

  let energyTodayDropdownRef = $state<HTMLDivElement | null>(null);

  let energyTotalSearch = $state('');

  let isEnergyTotalDropdownOpen = $state(false);

  let energyTotalDropdownRef = $state<HTMLDivElement | null>(null);

  let printerId = $state.raw<number | null>(untrack(() => plug?.printer_id || null));

  let testResult = $state.raw<{
    success: boolean;
    state?: string | null;
    device_name?: string | null;
  } | null>(null);

  let error = $state.raw<string | null>(null);

  // Power alert settings
  let powerAlertEnabled = $state(untrack(() => plug?.power_alert_enabled || false));

  let powerAlertHigh = $state<string>(untrack(() => plug?.power_alert_high?.toString() || ''));

  let powerAlertLow = $state<string>(untrack(() => plug?.power_alert_low?.toString() || ''));

  // Schedule settings
  let scheduleEnabled = $state(untrack(() => plug?.schedule_enabled || false));

  let scheduleOnTime = $state<string>(untrack(() => plug?.schedule_on_time || ''));

  let scheduleOffTime = $state<string>(untrack(() => plug?.schedule_off_time || ''));

  // Visibility options
  let showInSwitchbar = $state(untrack(() => plug?.show_in_switchbar || false));

  let showOnPrinterCard = $state(untrack(() => plug?.show_on_printer_card ?? true));

  // Discovery state
  let isScanning = $state(false);

  let scanProgress = $state.raw({ scanned: 0, total: 0 });

  let discoveredDevices = $state.raw<DiscoveredTasmotaDevice[]>([]);

  let scanPollRef: ReturnType<typeof setTimeout> | null = null;

  // Fetch printers for linking
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  // Fetch existing plugs to check for conflicts
  const existingPlugsRequest = createQuery(() => ({
    queryKey: ['smart-plugs'],
    queryFn: api.getSmartPlugs,
  }));
  const { data: existingPlugs } = $derived(existingPlugsRequest.current);

  // Fetch settings to check if HA is configured
  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsRequest.current);

  // Check if HA is properly configured
  const haConfigured = $derived(!!(settings?.ha_enabled && settings?.ha_url && (settings.ha_token || settings.ha_token_set)));

  // Debounce search input
  $effect(() => {
    const query = haEntitySearch;
    const timer = setTimeout(() => {
      debouncedSearch = query;
    }, 300);
    return () => clearTimeout(timer);
  });

  // Close dropdowns when clicking outside
  onMount(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (entityDropdownRef && !entityDropdownRef.contains(e.target as Node)) {
        isEntityDropdownOpen = false;
      }
      if (powerDropdownRef && !powerDropdownRef.contains(e.target as Node)) {
        isPowerDropdownOpen = false;
      }
      if (energyTodayDropdownRef && !energyTodayDropdownRef.contains(e.target as Node)) {
        isEnergyTodayDropdownOpen = false;
      }
      if (energyTotalDropdownRef && !energyTotalDropdownRef.contains(e.target as Node)) {
        isEnergyTotalDropdownOpen = false;
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  });

  // Fetch Home Assistant entities when in HA mode AND HA is configured
  const haEntitiesRequest = createQuery(() => ({
    queryKey: ['ha-entities', debouncedSearch],
    queryFn: () => api.getHAEntities(debouncedSearch || undefined),
    enabled: plugType === 'homeassistant' && haConfigured,
    retry: false,
    staleTime: 0,
  }));
  const {
    data: haEntities,
    isLoading: haEntitiesLoading,
    error: haEntitiesError,
  } = $derived(haEntitiesRequest.current);

  // Fetch Home Assistant sensor entities for energy monitoring
  const haSensorEntitiesRequest = createQuery(() => ({
    queryKey: ['ha-sensor-entities'],
    queryFn: api.getHASensorEntities,
    enabled: plugType === 'homeassistant' && haConfigured,
    retry: false,
    staleTime: 0,
  }));
  const { data: haSensorEntities } = $derived(haSensorEntitiesRequest.current);

  let scanGeneration = 0;
  function cancelPolling() {
    scanGeneration++;
    if (scanPollRef) clearTimeout(scanPollRef);
    scanPollRef = null;
  }
  onMount(() => cancelPolling);

  async function startScan() {
    cancelPolling();
    const generation = scanGeneration;
    isScanning = true;
    discoveredDevices = [];
    scanProgress = { scanned: 0, total: 0 };
    error = null;

    const failed = (cause: unknown) => {
      if (generation !== scanGeneration) return;
      isScanning = false;
      error = cause instanceof Error ? cause.message : $t('smartPlugs.failedToStartScan');
    };
    async function poll() {
      try {
        const status = await api.getTasmotaScanStatus();
        if (generation !== scanGeneration) return;
        const devices = await api.getDiscoveredTasmotaDevices();
        if (generation !== scanGeneration) return;
        scanProgress = { scanned: status.scanned, total: status.total };
        discoveredDevices = devices;
        isScanning = status.running;
        if (status.running) scanPollRef = setTimeout(poll, 500);
      } catch (cause) {
        failed(cause);
      }
    }
    try {
      await api.startTasmotaScan();
      if (generation === scanGeneration) await poll();
    } catch (cause) {
      failed(cause);
    }
  }

  async function stopScan() {
    cancelPolling();
    const generation = scanGeneration;
    try {
      await api.stopTasmotaScan();
    } catch (cause) {
      if (generation === scanGeneration && cause instanceof Error) error = cause.message;
    } finally {
      if (generation === scanGeneration) isScanning = false;
    }
  }

  // Select a discovered device
  const selectDevice = (device: DiscoveredTasmotaDevice) => {
    ipAddress = device.ip_address;
    name = device.name;
    testResult = null;
  };

  // Test connection mutation
  const testMutation = mutation({
    mutationFn: () => api.testSmartPlugConnection(ipAddress, username || null, password || null),
    onSuccess: (result) => {
      testResult = result;
      error = null;
      // Auto-fill name from device if empty
      if (!name && result.device_name) {
        name = result.device_name;
      }
    },
    onError: (err: Error) => {
      testResult = null;
      error = err.message;
    },
  });

  // Create mutation
  const createMutation = mutation({
    mutationFn: (data: SmartPlugCreate) => api.createSmartPlug(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      queryClient.invalidateQueries({ queryKey: ['smartPlugByPrinter'] });
      queryClient.invalidateQueries({ queryKey: ['scriptPlugsByPrinter'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  // Update mutation
  const updateMutation = mutation({
    mutationFn: (data: SmartPlugUpdate) => api.updateSmartPlug(plug!.id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      queryClient.invalidateQueries({ queryKey: ['smartPlugByPrinter'] });
      queryClient.invalidateQueries({ queryKey: ['scriptPlugsByPrinter'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  // For Tasmota plugs, only one per printer (physical device)
  // For HA scripts, allow multiple per printer
  const availablePrinters = $derived(
    printers?.filter((p) => {
      if (plugType === 'tasmota') {
        const hasTasmotaPlug = existingPlugs?.some(
          (ep) => ep.printer_id === p.id && ep.id !== plug?.id && ep.plug_type === 'tasmota',
        );
        return !hasTasmotaPlug;
      }
      // HA scripts can have multiple per printer
      return true;
    }),
  );

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    error = null;

    if (!name.trim()) {
      error = $t('smartPlugs.nameRequired');
      return;
    }

    if (plugType === 'tasmota' && !ipAddress.trim()) {
      error = 'IP address is required for Tasmota plugs';
      return;
    }

    if (plugType === 'homeassistant' && !haEntityId) {
      error = $t('smartPlugs.entityRequired');
      return;
    }

    if (plugType === 'mqtt') {
      // Check that at least one topic is configured (path is optional)
      const hasPower = mqttPowerTopic.trim();
      const hasEnergy = mqttEnergyTopic.trim();
      const hasState = mqttStateTopic.trim();

      if (!hasPower && !hasEnergy && !hasState) {
        error = $t('smartPlugs.mqttTopicRequired');
        return;
      }
    }

    if (plugType === 'rest') {
      if (!restOnUrl.trim() && !restOffUrl.trim()) {
        error = $t('smartPlugs.restUrlRequired');
        return;
      }
    }

    const data = {
      name: name.trim(),
      plug_type: plugType,
      ip_address: plugType === 'tasmota' ? ipAddress.trim() : null,
      ha_entity_id: plugType === 'homeassistant' ? haEntityId : null,
      // HA energy sensor entities (optional)
      ha_power_entity: plugType === 'homeassistant' ? haPowerEntity || null : null,
      ha_energy_today_entity: plugType === 'homeassistant' ? haEnergyTodayEntity || null : null,
      ha_energy_total_entity: plugType === 'homeassistant' ? haEnergyTotalEntity || null : null,
      // MQTT power fields
      mqtt_power_topic: plugType === 'mqtt' ? mqttPowerTopic.trim() || null : null,
      mqtt_power_path: plugType === 'mqtt' ? mqttPowerPath.trim() || null : null,
      mqtt_power_multiplier: plugType === 'mqtt' ? parseFloat(mqttPowerMultiplier) || 1 : 1,
      // MQTT energy fields
      mqtt_energy_topic: plugType === 'mqtt' ? mqttEnergyTopic.trim() || null : null,
      mqtt_energy_path: plugType === 'mqtt' ? mqttEnergyPath.trim() || null : null,
      mqtt_energy_multiplier: plugType === 'mqtt' ? parseFloat(mqttEnergyMultiplier) || 1 : 1,
      // MQTT state fields
      mqtt_state_topic: plugType === 'mqtt' ? mqttStateTopic.trim() || null : null,
      mqtt_state_path: plugType === 'mqtt' ? mqttStatePath.trim() || null : null,
      mqtt_state_on_value: plugType === 'mqtt' ? mqttStateOnValue.trim() || null : null,
      // REST fields
      rest_on_url: plugType === 'rest' ? restOnUrl.trim() || null : null,
      rest_on_body: plugType === 'rest' ? restOnBody.trim() || null : null,
      rest_off_url: plugType === 'rest' ? restOffUrl.trim() || null : null,
      rest_off_body: plugType === 'rest' ? restOffBody.trim() || null : null,
      rest_method: plugType === 'rest' ? restMethod : null,
      rest_headers: plugType === 'rest' ? restHeaders.trim() || null : null,
      rest_status_url: plugType === 'rest' ? restStatusUrl.trim() || null : null,
      rest_status_path: plugType === 'rest' ? restStatusPath.trim() || null : null,
      rest_status_on_value: plugType === 'rest' ? restStatusOnValue.trim() || null : null,
      rest_power_url: plugType === 'rest' ? restPowerUrl.trim() || null : null,
      rest_power_path: plugType === 'rest' ? restPowerPath.trim() || null : null,
      rest_power_multiplier: plugType === 'rest' ? parseFloat(restPowerMultiplier) || 1 : 1,
      rest_energy_url: plugType === 'rest' ? restEnergyUrl.trim() || null : null,
      rest_energy_path: plugType === 'rest' ? restEnergyPath.trim() || null : null,
      rest_energy_multiplier: plugType === 'rest' ? parseFloat(restEnergyMultiplier) || 1 : 1,
      username: plugType === 'tasmota' ? username.trim() || null : null,
      password: plugType === 'tasmota' ? password.trim() || null : null,
      printer_id: plugType === 'mqtt' ? null : printerId,
      // Power alerts
      power_alert_enabled: powerAlertEnabled,
      power_alert_high: powerAlertHigh ? parseFloat(powerAlertHigh) : null,
      power_alert_low: powerAlertLow ? parseFloat(powerAlertLow) : null,
      // Schedule
      schedule_enabled: plugType !== 'mqtt' && scheduleEnabled,
      schedule_on_time: plugType === 'mqtt' ? null : scheduleOnTime || null,
      schedule_off_time: plugType === 'mqtt' ? null : scheduleOffTime || null,
      // Visibility
      show_in_switchbar: showInSwitchbar,
      show_on_printer_card: showOnPrinterCard,
    };

    if (isEditing) {
      updateMutation.mutate(data);
    } else {
      createMutation.mutate(data);
    }
  };

  const isPending = $derived(createMutation.isPending || updateMutation.isPending);
</script>

<Modal label={isEditing ? $t('smartPlugs.editTitle') : $t('smartPlugs.addTitle')} close={onClose} class="flex flex-col">
    <!-- Header -->
    <div
      class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary flex-shrink-0"
    >
      <h2 class="text-lg font-semibold text-white">
        {isEditing ? $t('smartPlugs.editTitle') : $t('smartPlugs.addTitle')}
      </h2>
      <button onclick={onClose} class="text-bambu-gray hover:text-white transition-colors">
        <X class="w-5 h-5" />
      </button>
    </div>

    <!-- Form -->
    <form onsubmit={handleSubmit} class="p-6 space-y-4 overflow-y-auto">
      {#if error}<div
          class="p-3 bg-red-100 dark:bg-red-500/20 border border-red-400 dark:border-red-500/50 rounded-lg text-sm text-red-700 dark:text-red-400"
        >
          {error}
        </div>{/if}

      <!-- Plug Type Selector - only show when not editing -->
      {#if !isEditing}<div class="flex gap-2 mb-2">
          <button
            type="button"
            onclick={() => {
              plugType = 'tasmota';
              testResult = null;
              error = null;
            }}
            class={`flex-1 flex items-center justify-center gap-2 px-3 py-2.5 rounded-lg font-medium transition-colors ${
              plugType === 'tasmota'
                ? 'bg-bambu-green text-white'
                : 'bg-bambu-dark text-bambu-gray hover:text-white border border-bambu-dark-tertiary'
            }`}
          >
            <Plug class="w-4 h-4" />
            Tasmota
          </button>
          <button
            type="button"
            onclick={() => {
              plugType = 'homeassistant';
              testResult = null;
              error = null;
            }}
            class={`flex-1 flex items-center justify-center gap-2 px-3 py-2.5 rounded-lg font-medium transition-colors ${
              plugType === 'homeassistant'
                ? 'bg-bambu-green text-white'
                : 'bg-bambu-dark text-bambu-gray hover:text-white border border-bambu-dark-tertiary'
            }`}
          >
            <Home class="w-4 h-4" />
            HA
          </button>
          <button
            type="button"
            onclick={() => {
              plugType = 'mqtt';
              testResult = null;
              error = null;
            }}
            class={`flex-1 flex items-center justify-center gap-2 px-3 py-2.5 rounded-lg font-medium transition-colors ${
              plugType === 'mqtt'
                ? 'bg-bambu-green text-white'
                : 'bg-bambu-dark text-bambu-gray hover:text-white border border-bambu-dark-tertiary'
            }`}
          >
            <Radio class="w-4 h-4" />
            MQTT
          </button>
          <button
            type="button"
            onclick={() => {
              plugType = 'rest';
              testResult = null;
              error = null;
            }}
            class={`flex-1 flex items-center justify-center gap-2 px-3 py-2.5 rounded-lg font-medium transition-colors ${
              plugType === 'rest'
                ? 'bg-bambu-green text-white'
                : 'bg-bambu-dark text-bambu-gray hover:text-white border border-bambu-dark-tertiary'
            }`}
          >
            <Globe class="w-4 h-4" />
            REST
          </button>
        </div>{/if}

      <!-- Discovery Section - only show when not editing and Tasmota is selected -->
      {#if !isEditing && plugType === 'tasmota'}<div class="space-y-3">
          <!-- Scan button - auto-detects network -->
          {#if isScanning}<Button type="button" variant="secondary" onclick={stopScan} class="w-full">
              <X class="w-4 h-4" />
              {$t('smartPlugs.stopScanning')}
            </Button>{:else}<Button type="button" variant="primary" onclick={startScan} class="w-full">
              <Search class="w-4 h-4" />
              {$t('smartPlugs.discoverTasmota')}
            </Button>{/if}

          <!-- Progress bar -->
          {#if isScanning && scanProgress.total > 0}<div class="space-y-1">
              <div class="flex justify-between text-xs text-bambu-gray">
                <span>{$t('smartPlugs.addSmartPlug.scanningNetwork')}</span>
                <span>{scanProgress.scanned} / {scanProgress.total}</span>
              </div>
              <div class="w-full bg-bambu-dark-tertiary rounded-full h-2">
                <div
                  class="bg-bambu-green h-2 rounded-full transition-all duration-300"
                  style:width={`${(scanProgress.scanned / scanProgress.total) * 100}%`}
                ></div>
              </div>
            </div>{/if}

          <!-- Discovered devices -->
          {#if discoveredDevices.length > 0}<div class="space-y-2">
              <p class="text-xs text-bambu-gray">
                {$t('smartPlugs.foundDevices', { count: discoveredDevices.length })}
              </p>
              <div class="max-h-40 overflow-y-auto space-y-1">
                {#each discoveredDevices as device (device.ip_address)}
                  <button
                    type="button"
                    onclick={() => selectDevice(device)}
                    class="w-full flex items-center justify-between p-2 bg-bambu-dark hover:bg-bambu-dark-tertiary rounded-lg transition-colors text-left border border-bambu-dark-tertiary"
                  >
                    <div class="flex items-center gap-2">
                      <Plug class="w-4 h-4 text-bambu-green" />
                      <div>
                        <p class="text-sm text-white">{device.name}</p>
                        <p class="text-xs text-bambu-gray">{device.ip_address}</p>
                      </div>
                    </div>
                    {#if device.state}<span
                        class={`flex items-center gap-1 text-xs ${
                          device.state === 'ON' ? 'text-bambu-green' : 'text-bambu-gray'
                        }`}
                      >
                        <Power class="w-3 h-3" />
                        {device.state}
                      </span>{/if}
                  </button>
                {/each}
              </div>
            </div>{/if}

          {#if !isScanning && discoveredDevices.length === 0 && scanProgress.total > 0}<p
              class="text-xs text-bambu-gray text-center py-2"
            >
              {$t('smartPlugs.noDevicesFound')}
            </p>{/if}
        </div>{/if}

      <!-- Home Assistant Entity Selector - only show when HA is selected -->
      {#if plugType === 'homeassistant'}<div class="space-y-3">
          <!-- HA not configured -->
          {#if !haConfigured}<div class="space-y-3">
              <div
                class="p-3 bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-400 dark:border-yellow-500/50 rounded-lg text-sm text-yellow-700 dark:text-yellow-400"
              >
                {$t('smartPlugs.haNotConfigured')}{' '}
                <span class="font-medium">{$t('smartPlugs.haSettingsPath')}</span>
              </div>
              <div>
                <label
                  for="smart-plug-ha-entity-unavailable"
                  class="block text-sm text-bambu-gray mb-1 opacity-50"
                >
                  {$t('smartPlugs.selectEntity')}
                </label>
                <select
                  id="smart-plug-ha-entity-unavailable"
                  disabled
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray cursor-not-allowed opacity-50"
                >
                  <option>{$t('smartPlugs.addSmartPlug.chooseEntity')}</option>
                </select>
              </div>
            </div>{/if}

          <!-- HA configured - show loading/entities -->
          {#if haConfigured}
            {#if haEntitiesLoading}<div class="flex items-center justify-center py-4 text-bambu-gray">
                <Loader2 class="w-5 h-5 animate-spin mr-2" />
                {$t('smartPlugs.loadingEntities')}
              </div>{/if}

            {#if haEntitiesError}<div
                class="p-3 bg-red-100 dark:bg-red-500/20 border border-red-400 dark:border-red-500/50 rounded-lg text-sm text-red-700 dark:text-red-400"
              >
                {$t('smartPlugs.failedToLoadEntities', { error: (haEntitiesError as Error).message })}
              </div>{/if}

            <!-- Searchable Entity Dropdown -->
            {#snippet entityOptions0()}
              {@const configuredEntityIds =
                existingPlugs
                  ?.filter((p) => p.ha_entity_id && p.id !== plug?.id)
                  .map((p) => p.ha_entity_id) || []}
              {@const availableEntities = (haEntities || []).filter(
                (e) => !configuredEntityIds.includes(e.entity_id),
              )}
              {@const selectedEntity = haEntities?.find((e) => e.entity_id === haEntityId)}
              <div bind:this={entityDropdownRef} class="relative">
                <label for="smart-plug-ha-entity" class="block text-sm text-bambu-gray mb-1">
                  {$t('smartPlugs.selectEntity')}
                </label>
                <div class="relative">
                  <Search
                    class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                  />
                  <input
                    id="smart-plug-ha-entity"
                    type="text"
                    value={isEntityDropdownOpen
                      ? haEntitySearch
                      : selectedEntity
                        ? `${selectedEntity.friendly_name} (${selectedEntity.entity_id})`
                        : ''}
                    oninput={(e) => {
                      haEntitySearch = e.currentTarget.value;
                      if (!isEntityDropdownOpen) isEntityDropdownOpen = true;
                    }}
                    onfocus={() => {
                      isEntityDropdownOpen = true;
                      haEntitySearch = '';
                    }}
                    placeholder={$t('smartPlugs.addSmartPlug.searchEntities')}
                    class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                  {#if haEntityId && !isEntityDropdownOpen}<button
                      type="button"
                      onclick={() => {
                        haEntityId = '';
                        haEntitySearch = '';
                      }}
                      class="absolute right-2 top-1/2 -translate-y-1/2 p-1 hover:bg-bambu-dark-tertiary rounded"
                    >
                      <X class="w-4 h-4 text-bambu-gray hover:text-white" />
                    </button>{/if}
                  {#if haEntitiesLoading}<Loader2
                      class="absolute right-2 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray animate-spin"
                    />{/if}
                </div>

                <!-- Dropdown -->
                {#if isEntityDropdownOpen}<div
                    class="absolute z-50 w-full mt-1 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-60 overflow-y-auto"
                  >
                    {#if haEntitiesLoading}<div
                        class="px-3 py-2 text-sm text-bambu-gray flex items-center gap-2"
                      >
                        <Loader2 class="w-4 h-4 animate-spin" />
                        {$t('smartPlugs.loading')}
                      </div>{/if}
                    {#if !haEntitiesLoading && availableEntities.length === 0}<div
                        class="px-3 py-2 text-sm text-bambu-gray"
                      >
                        {debouncedSearch
                          ? $t('smartPlugs.noEntitiesMatching', { search: debouncedSearch })
                          : $t('smartPlugs.noEntitiesAvailable')}
                      </div>{/if}
                    {#if !haEntitiesLoading}{#each availableEntities as entity (entity.entity_id)}
                        <button
                          type="button"
                          onclick={() => {
                            haEntityId = entity.entity_id;
                            isEntityDropdownOpen = false;
                            haEntitySearch = '';
                            // Auto-fill name
                            if (!name) {
                              name = entity.friendly_name;
                            }
                          }}
                          class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary transition-colors ${
                            entity.entity_id === haEntityId
                              ? 'bg-bambu-green/20 text-bambu-green'
                              : 'text-white'
                          }`}
                        >
                          <div class="font-medium">{entity.friendly_name}</div>
                          <div class="text-xs text-bambu-gray flex items-center justify-between">
                            <span>{entity.entity_id}</span>
                            <span class={entity.state === 'on' ? 'text-bambu-green' : ''}>
                              {entity.state}
                            </span>
                          </div>
                        </button>
                      {/each}{/if}
                  </div>{/if}

                <p class="text-xs text-bambu-gray mt-1">
                  {debouncedSearch
                    ? $t('smartPlugs.searchingEntities', { count: availableEntities.length })
                    : $t('smartPlugs.showingEntities', { count: availableEntities.length })}
                </p>
              </div>
            {/snippet}
            {@render entityOptions0()}

            <!-- Energy Monitoring Section (Optional) -->
            {#if haEntityId && haSensorEntities && haSensorEntities.length > 0}<div
                class="border-t border-bambu-dark-tertiary pt-4 mt-4 space-y-3"
              >
                <div>
                  <p class="text-white font-medium mb-1">{$t('smartPlugs.energyMonitoringOptional')}</p>
                  <p class="text-xs text-bambu-gray mb-3">
                    {$t('smartPlugs.energyMonitoringHint')}
                  </p>
                </div>

                <!-- Power Sensor (W) -->
                {#snippet entityOptions1()}
                  {@const powerSensors = haSensorEntities.filter(
                    (s) =>
                      s.unit_of_measurement === 'W' ||
                      s.unit_of_measurement === 'kW' ||
                      s.unit_of_measurement === 'mW',
                  )}
                  {@const filteredPowerSensors = powerSensorSearch
                    ? powerSensors.filter(
                        (s) =>
                          s.entity_id.toLowerCase().includes(powerSensorSearch.toLowerCase()) ||
                          s.friendly_name.toLowerCase().includes(powerSensorSearch.toLowerCase()),
                      )
                    : powerSensors}
                  {@const selectedPowerSensor = haSensorEntities.find((s) => s.entity_id === haPowerEntity)}
                  <div bind:this={powerDropdownRef} class="relative">
                    <label for="smart-plug-ha-power-sensor" class="block text-sm text-bambu-gray mb-1">
                      {$t('smartPlugs.powerSensorW')}
                    </label>
                    <div class="relative">
                      <Search
                        class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                      <input
                        id="smart-plug-ha-power-sensor"
                        type="text"
                        value={isPowerDropdownOpen
                          ? powerSensorSearch
                          : selectedPowerSensor
                            ? `${selectedPowerSensor.friendly_name} (${selectedPowerSensor.state} ${selectedPowerSensor.unit_of_measurement})`
                            : ''}
                        oninput={(e) => {
                          powerSensorSearch = e.currentTarget.value;
                          if (!isPowerDropdownOpen) isPowerDropdownOpen = true;
                        }}
                        onfocus={() => {
                          isPowerDropdownOpen = true;
                          powerSensorSearch = '';
                        }}
                        placeholder={$t('smartPlugs.addSmartPlug.placeholders.searchPowerSensors')}
                        class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                      />
                      {#if haPowerEntity && !isPowerDropdownOpen}<button
                          type="button"
                          onclick={() => {
                            haPowerEntity = '';
                            powerSensorSearch = '';
                          }}
                          class="absolute right-2 top-1/2 -translate-y-1/2 p-1 hover:bg-bambu-dark-tertiary rounded"
                        >
                          <X class="w-4 h-4 text-bambu-gray hover:text-white" />
                        </button>{/if}
                    </div>
                    {#if isPowerDropdownOpen}<div
                        class="absolute z-50 w-full mt-1 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
                      >
                        <button
                          type="button"
                          onclick={() => {
                            haPowerEntity = '';
                            isPowerDropdownOpen = false;
                            powerSensorSearch = '';
                          }}
                          class="w-full px-3 py-2 text-left text-sm text-bambu-gray hover:bg-bambu-dark-tertiary"
                        >
                          {$t('smartPlugs.none')}
                        </button>
                        {#each filteredPowerSensors as sensor (sensor.entity_id)}
                          <button
                            type="button"
                            onclick={() => {
                              haPowerEntity = sensor.entity_id;
                              isPowerDropdownOpen = false;
                              powerSensorSearch = '';
                            }}
                            class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                              sensor.entity_id === haPowerEntity
                                ? 'bg-bambu-green/20 text-bambu-green'
                                : 'text-white'
                            }`}
                          >
                            <div class="font-medium">{sensor.friendly_name}</div>
                            <div class="text-xs text-bambu-gray">
                              {sensor.entity_id} • {sensor.state}
                              {sensor.unit_of_measurement}
                            </div>
                          </button>
                        {/each}
                        {#if filteredPowerSensors.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
                            {$t('smartPlugs.noMatchingSensors')}
                          </div>{/if}
                      </div>{/if}
                  </div>
                {/snippet}
                {@render entityOptions1()}

                <!-- Energy Today (kWh) -->
                {#snippet entityOptions2()}
                  {@const energySensors = haSensorEntities.filter(
                    (s) =>
                      s.unit_of_measurement === 'kWh' ||
                      s.unit_of_measurement === 'Wh' ||
                      s.unit_of_measurement === 'MWh',
                  )}
                  {@const filteredEnergySensors = energyTodaySearch
                    ? energySensors.filter(
                        (s) =>
                          s.entity_id.toLowerCase().includes(energyTodaySearch.toLowerCase()) ||
                          s.friendly_name.toLowerCase().includes(energyTodaySearch.toLowerCase()),
                      )
                    : energySensors}
                  {@const selectedSensor = haSensorEntities.find((s) => s.entity_id === haEnergyTodayEntity)}
                  <div bind:this={energyTodayDropdownRef} class="relative">
                    <label for="smart-plug-ha-energy-today" class="block text-sm text-bambu-gray mb-1">
                      {$t('smartPlugs.energyTodayKwh')}
                    </label>
                    <div class="relative">
                      <Search
                        class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                      <input
                        id="smart-plug-ha-energy-today"
                        type="text"
                        value={isEnergyTodayDropdownOpen
                          ? energyTodaySearch
                          : selectedSensor
                            ? `${selectedSensor.friendly_name} (${selectedSensor.state} ${selectedSensor.unit_of_measurement})`
                            : ''}
                        oninput={(e) => {
                          energyTodaySearch = e.currentTarget.value;
                          if (!isEnergyTodayDropdownOpen) isEnergyTodayDropdownOpen = true;
                        }}
                        onfocus={() => {
                          isEnergyTodayDropdownOpen = true;
                          energyTodaySearch = '';
                        }}
                        placeholder={$t('smartPlugs.addSmartPlug.placeholders.searchEnergySensors')}
                        class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                      />
                      {#if haEnergyTodayEntity && !isEnergyTodayDropdownOpen}<button
                          type="button"
                          onclick={() => {
                            haEnergyTodayEntity = '';
                            energyTodaySearch = '';
                          }}
                          class="absolute right-2 top-1/2 -translate-y-1/2 p-1 hover:bg-bambu-dark-tertiary rounded"
                        >
                          <X class="w-4 h-4 text-bambu-gray hover:text-white" />
                        </button>{/if}
                    </div>
                    {#if isEnergyTodayDropdownOpen}<div
                        class="absolute z-50 w-full mt-1 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
                      >
                        <button
                          type="button"
                          onclick={() => {
                            haEnergyTodayEntity = '';
                            isEnergyTodayDropdownOpen = false;
                            energyTodaySearch = '';
                          }}
                          class="w-full px-3 py-2 text-left text-sm text-bambu-gray hover:bg-bambu-dark-tertiary"
                        >
                          {$t('smartPlugs.none')}
                        </button>
                        {#each filteredEnergySensors as sensor (sensor.entity_id)}
                          <button
                            type="button"
                            onclick={() => {
                              haEnergyTodayEntity = sensor.entity_id;
                              isEnergyTodayDropdownOpen = false;
                              energyTodaySearch = '';
                            }}
                            class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                              sensor.entity_id === haEnergyTodayEntity
                                ? 'bg-bambu-green/20 text-bambu-green'
                                : 'text-white'
                            }`}
                          >
                            <div class="font-medium">{sensor.friendly_name}</div>
                            <div class="text-xs text-bambu-gray">
                              {sensor.entity_id} • {sensor.state}
                              {sensor.unit_of_measurement}
                            </div>
                          </button>
                        {/each}
                        {#if filteredEnergySensors.length === 0}<div
                            class="px-3 py-2 text-sm text-bambu-gray"
                          >
                            {$t('smartPlugs.noMatchingSensors')}
                          </div>{/if}
                      </div>{/if}
                  </div>
                {/snippet}
                {@render entityOptions2()}

                <!-- Total Energy (kWh) -->
                {#snippet entityOptions3()}
                  {@const energySensors = haSensorEntities.filter(
                    (s) =>
                      s.unit_of_measurement === 'kWh' ||
                      s.unit_of_measurement === 'Wh' ||
                      s.unit_of_measurement === 'MWh',
                  )}
                  {@const filteredEnergySensors = energyTotalSearch
                    ? energySensors.filter(
                        (s) =>
                          s.entity_id.toLowerCase().includes(energyTotalSearch.toLowerCase()) ||
                          s.friendly_name.toLowerCase().includes(energyTotalSearch.toLowerCase()),
                      )
                    : energySensors}
                  {@const selectedSensor = haSensorEntities.find((s) => s.entity_id === haEnergyTotalEntity)}
                  <div bind:this={energyTotalDropdownRef} class="relative">
                    <label for="smart-plug-ha-energy-total" class="block text-sm text-bambu-gray mb-1">
                      {$t('smartPlugs.totalEnergyKwh')}
                    </label>
                    <div class="relative">
                      <Search
                        class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                      <input
                        id="smart-plug-ha-energy-total"
                        type="text"
                        value={isEnergyTotalDropdownOpen
                          ? energyTotalSearch
                          : selectedSensor
                            ? `${selectedSensor.friendly_name} (${selectedSensor.state} ${selectedSensor.unit_of_measurement})`
                            : ''}
                        oninput={(e) => {
                          energyTotalSearch = e.currentTarget.value;
                          if (!isEnergyTotalDropdownOpen) isEnergyTotalDropdownOpen = true;
                        }}
                        onfocus={() => {
                          isEnergyTotalDropdownOpen = true;
                          energyTotalSearch = '';
                        }}
                        placeholder={$t('smartPlugs.addSmartPlug.placeholders.searchEnergySensors')}
                        class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                      />
                      {#if haEnergyTotalEntity && !isEnergyTotalDropdownOpen}<button
                          type="button"
                          onclick={() => {
                            haEnergyTotalEntity = '';
                            energyTotalSearch = '';
                          }}
                          class="absolute right-2 top-1/2 -translate-y-1/2 p-1 hover:bg-bambu-dark-tertiary rounded"
                        >
                          <X class="w-4 h-4 text-bambu-gray hover:text-white" />
                        </button>{/if}
                    </div>
                    {#if isEnergyTotalDropdownOpen}<div
                        class="absolute z-50 w-full mt-1 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
                      >
                        <button
                          type="button"
                          onclick={() => {
                            haEnergyTotalEntity = '';
                            isEnergyTotalDropdownOpen = false;
                            energyTotalSearch = '';
                          }}
                          class="w-full px-3 py-2 text-left text-sm text-bambu-gray hover:bg-bambu-dark-tertiary"
                        >
                          {$t('smartPlugs.none')}
                        </button>
                        {#each filteredEnergySensors as sensor (sensor.entity_id)}
                          <button
                            type="button"
                            onclick={() => {
                              haEnergyTotalEntity = sensor.entity_id;
                              isEnergyTotalDropdownOpen = false;
                              energyTotalSearch = '';
                            }}
                            class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                              sensor.entity_id === haEnergyTotalEntity
                                ? 'bg-bambu-green/20 text-bambu-green'
                                : 'text-white'
                            }`}
                          >
                            <div class="font-medium">{sensor.friendly_name}</div>
                            <div class="text-xs text-bambu-gray">
                              {sensor.entity_id} • {sensor.state}
                              {sensor.unit_of_measurement}
                            </div>
                          </button>
                        {/each}
                        {#if filteredEnergySensors.length === 0}<div
                            class="px-3 py-2 text-sm text-bambu-gray"
                          >
                            {$t('smartPlugs.noMatchingSensors')}
                          </div>{/if}
                      </div>{/if}
                  </div>
                {/snippet}
                {@render entityOptions3()}
              </div>{/if}
          {/if}
        </div>{/if}

      <!-- MQTT Configuration - only show when MQTT is selected -->
      {#if plugType === 'mqtt'}<div class="space-y-3">
          <!-- MQTT broker not configured -->
          {#if !settings?.mqtt_broker}<div
              class="p-3 bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-400 dark:border-yellow-500/50 rounded-lg text-sm text-yellow-700 dark:text-yellow-400"
            >
              {$t('smartPlugs.mqttNotConfigured')}{' '}
              <span class="font-medium">{$t('smartPlugs.mqttSettingsPath')}</span>
              {' '}{$t('smartPlugs.mqttNotConfiguredSuffix')}
            </div>{/if}

          <!-- MQTT broker configured - show fields -->
          {#if settings?.mqtt_broker}
            <div
              class="p-3 bg-blue-50 dark:bg-blue-500/10 border border-blue-300 dark:border-blue-500/30 rounded-lg text-sm text-blue-700 dark:text-blue-300"
            >
              <p class="font-medium mb-1">{$t('smartPlugs.monitorOnly')}</p>
              <p class="text-xs opacity-80">
                {$t('smartPlugs.mqttMonitorOnlyDescription')}
              </p>
            </div>

            <!-- Power Section -->
            <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
              <p id="smart-plug-mqtt-power-heading" class="text-white font-medium text-sm">
                {$t('smartPlugs.powerMonitoring')}
              </p>
              <div>
                <label
                  id="smart-plug-mqtt-power-topic-label"
                  for="smart-plug-mqtt-power-topic"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.topic')}
                </label>
                <input
                  id="smart-plug-mqtt-power-topic"
                  aria-labelledby="smart-plug-mqtt-power-heading smart-plug-mqtt-power-topic-label"
                  type="text"
                  value={mqttPowerTopic}
                  oninput={(e) => (mqttPowerTopic = e.currentTarget.value)}
                  placeholder="zigbee2mqtt/shelly-working-room"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div class="grid grid-cols-2 gap-3">
                <div>
                  <label
                    id="smart-plug-mqtt-power-path-label"
                    for="smart-plug-mqtt-power-path"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.jsonPath')}
                  </label>
                  <input
                    id="smart-plug-mqtt-power-path"
                    aria-labelledby="smart-plug-mqtt-power-heading smart-plug-mqtt-power-path-label"
                    type="text"
                    value={mqttPowerPath}
                    oninput={(e) => (mqttPowerPath = e.currentTarget.value)}
                    placeholder="power_l1"
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
                <div>
                  <label
                    id="smart-plug-mqtt-power-multiplier-label"
                    for="smart-plug-mqtt-power-multiplier"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.multiplier')}
                  </label>
                  <input
                    id="smart-plug-mqtt-power-multiplier"
                    aria-labelledby="smart-plug-mqtt-power-heading smart-plug-mqtt-power-multiplier-label"
                    type="text"
                    value={mqttPowerMultiplier}
                    oninput={(e) => (mqttPowerMultiplier = e.currentTarget.value)}
                    placeholder="1"
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
              </div>
              <p class="text-xs text-bambu-gray" style:white-space={'pre-line'}>
                {$t('smartPlugs.mqttPowerHint')}
              </p>
            </div>

            <!-- Energy Section -->
            <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
              <p id="smart-plug-mqtt-energy-heading" class="text-white font-medium text-sm">
                {$t('smartPlugs.energyMonitoring')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </p>
              <div>
                <label
                  id="smart-plug-mqtt-energy-topic-label"
                  for="smart-plug-mqtt-energy-topic"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.topic')}
                </label>
                <input
                  id="smart-plug-mqtt-energy-topic"
                  aria-labelledby="smart-plug-mqtt-energy-heading smart-plug-mqtt-energy-topic-label"
                  type="text"
                  value={mqttEnergyTopic}
                  oninput={(e) => (mqttEnergyTopic = e.currentTarget.value)}
                  placeholder="Same as power topic, or different"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div class="grid grid-cols-2 gap-3">
                <div>
                  <label
                    id="smart-plug-mqtt-energy-path-label"
                    for="smart-plug-mqtt-energy-path"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.jsonPath')}
                  </label>
                  <input
                    id="smart-plug-mqtt-energy-path"
                    aria-labelledby="smart-plug-mqtt-energy-heading smart-plug-mqtt-energy-path-label"
                    type="text"
                    value={mqttEnergyPath}
                    oninput={(e) => (mqttEnergyPath = e.currentTarget.value)}
                    placeholder="energy_l1"
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
                <div>
                  <label
                    id="smart-plug-mqtt-energy-multiplier-label"
                    for="smart-plug-mqtt-energy-multiplier"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.multiplier')}
                  </label>
                  <input
                    id="smart-plug-mqtt-energy-multiplier"
                    aria-labelledby="smart-plug-mqtt-energy-heading smart-plug-mqtt-energy-multiplier-label"
                    type="text"
                    value={mqttEnergyMultiplier}
                    oninput={(e) => (mqttEnergyMultiplier = e.currentTarget.value)}
                    placeholder="1"
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
              </div>
              <p class="text-xs text-bambu-gray" style:white-space={'pre-line'}>
                {$t('smartPlugs.mqttEnergyHint')}
              </p>
            </div>

            <!-- State Section -->
            <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
              <p id="smart-plug-mqtt-state-heading" class="text-white font-medium text-sm">
                {$t('smartPlugs.stateMonitoring')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </p>
              <div>
                <label
                  id="smart-plug-mqtt-state-topic-label"
                  for="smart-plug-mqtt-state-topic"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.topic')}
                </label>
                <input
                  id="smart-plug-mqtt-state-topic"
                  aria-labelledby="smart-plug-mqtt-state-heading smart-plug-mqtt-state-topic-label"
                  type="text"
                  value={mqttStateTopic}
                  oninput={(e) => (mqttStateTopic = e.currentTarget.value)}
                  placeholder="Same as power topic, or different"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div class="grid grid-cols-2 gap-3">
                <div>
                  <label
                    id="smart-plug-mqtt-state-path-label"
                    for="smart-plug-mqtt-state-path"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.jsonPath')}
                  </label>
                  <input
                    id="smart-plug-mqtt-state-path"
                    aria-labelledby="smart-plug-mqtt-state-heading smart-plug-mqtt-state-path-label"
                    type="text"
                    value={mqttStatePath}
                    oninput={(e) => (mqttStatePath = e.currentTarget.value)}
                    placeholder="state_l1"
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
                <div>
                  <label
                    id="smart-plug-mqtt-state-on-value-label"
                    for="smart-plug-mqtt-state-on-value"
                    class="block text-sm text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.onValue')}
                  </label>
                  <input
                    id="smart-plug-mqtt-state-on-value"
                    aria-labelledby="smart-plug-mqtt-state-heading smart-plug-mqtt-state-on-value-label"
                    type="text"
                    value={mqttStateOnValue}
                    oninput={(e) => (mqttStateOnValue = e.currentTarget.value)}
                    placeholder={$t('smartPlugs.addSmartPlug.placeholders.mqttStateOnValue')}
                    class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                  />
                </div>
              </div>
              <p class="text-xs text-bambu-gray" style:white-space={'pre-line'}>
                {$t('smartPlugs.mqttStateHint')}
              </p>
            </div>
          {/if}
        </div>{/if}

      <!-- REST API Section -->
      {#if plugType === 'rest'}<div class="space-y-3">
          <!-- Control Section -->
          <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
            <p id="smart-plug-rest-control-heading" class="text-white font-medium text-sm">
              {$t('smartPlugs.restControl')}
            </p>
            <div>
              <label
                id="smart-plug-rest-method-label"
                for="smart-plug-rest-method"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restMethod')}
              </label>
              <select
                id="smart-plug-rest-method"
                aria-labelledby="smart-plug-rest-control-heading smart-plug-rest-method-label"
                value={restMethod}
                onchange={(e) => (restMethod = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              >
                <option value="GET">GET</option>
                <option value="POST">POST</option>
                <option value="PUT">PUT</option>
                <option value="PATCH">PATCH</option>
              </select>
            </div>
            <div>
              <label
                id="smart-plug-rest-on-url-label"
                for="smart-plug-rest-on-url"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restOnUrl')}
              </label>
              <input
                id="smart-plug-rest-on-url"
                aria-labelledby="smart-plug-rest-control-heading smart-plug-rest-on-url-label"
                type="text"
                value={restOnUrl}
                oninput={(e) => {
                  restOnUrl = e.currentTarget.value;
                  testResult = null;
                }}
                placeholder="http://openhab:8080/rest/items/MyPlug"
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div>
              <label
                id="smart-plug-rest-on-body-label"
                for="smart-plug-rest-on-body"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restOnBody')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </label>
              <input
                id="smart-plug-rest-on-body"
                aria-labelledby="smart-plug-rest-control-heading smart-plug-rest-on-body-label"
                type="text"
                value={restOnBody}
                oninput={(e) => (restOnBody = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restBodyHint')}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div>
              <label
                id="smart-plug-rest-off-url-label"
                for="smart-plug-rest-off-url"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restOffUrl')}
              </label>
              <input
                id="smart-plug-rest-off-url"
                aria-labelledby="smart-plug-rest-control-heading smart-plug-rest-off-url-label"
                type="text"
                value={restOffUrl}
                oninput={(e) => {
                  restOffUrl = e.currentTarget.value;
                  testResult = null;
                }}
                placeholder="http://openhab:8080/rest/items/MyPlug"
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div>
              <label
                id="smart-plug-rest-off-body-label"
                for="smart-plug-rest-off-body"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restOffBody')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </label>
              <input
                id="smart-plug-rest-off-body"
                aria-labelledby="smart-plug-rest-control-heading smart-plug-rest-off-body-label"
                type="text"
                value={restOffBody}
                oninput={(e) => (restOffBody = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restBodyHint')}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
          </div>

          <!-- Headers Section -->
          <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
            <label for="smart-plug-rest-headers" class="text-white font-medium text-sm">
              {$t('smartPlugs.restHeaders')}
              <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
            </label>
            <div>
              <textarea
                id="smart-plug-rest-headers"
                value={restHeaders}
                oninput={(e) => (restHeaders = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restHeadersHint')}
                rows={2}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none font-mono text-sm"
              ></textarea>
            </div>
          </div>

          <!-- Status Polling Section (optional) -->
          <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
            <p id="smart-plug-rest-status-heading" class="text-white font-medium text-sm">
              {$t('smartPlugs.stateMonitoring')}
              <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
            </p>
            <div>
              <label
                id="smart-plug-rest-status-url-label"
                for="smart-plug-rest-status-url"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restStatusUrl')}
              </label>
              <input
                id="smart-plug-rest-status-url"
                aria-labelledby="smart-plug-rest-status-heading smart-plug-rest-status-url-label"
                type="text"
                value={restStatusUrl}
                oninput={(e) => (restStatusUrl = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restStatusHint')}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label
                  id="smart-plug-rest-status-path-label"
                  for="smart-plug-rest-status-path"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restStatusPath')}
                </label>
                <input
                  id="smart-plug-rest-status-path"
                  aria-labelledby="smart-plug-rest-status-heading smart-plug-rest-status-path-label"
                  type="text"
                  value={restStatusPath}
                  oninput={(e) => (restStatusPath = e.currentTarget.value)}
                  placeholder={$t('smartPlugs.restPathHint')}
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div>
                <label
                  id="smart-plug-rest-status-on-value-label"
                  for="smart-plug-rest-status-on-value"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restStatusOnValue')}
                </label>
                <input
                  id="smart-plug-rest-status-on-value"
                  aria-labelledby="smart-plug-rest-status-heading smart-plug-rest-status-on-value-label"
                  type="text"
                  value={restStatusOnValue}
                  oninput={(e) => (restStatusOnValue = e.currentTarget.value)}
                  placeholder="ON"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
            </div>
          </div>

          <!-- Energy Monitoring (optional) -->
          <div class="space-y-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
            <p id="smart-plug-rest-energy-heading" class="text-white font-medium text-sm">
              {$t('smartPlugs.energyMonitoring')}
              <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
            </p>

            <!-- Power -->
            <div>
              <label
                id="smart-plug-rest-power-url-label"
                for="smart-plug-rest-power-url"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restPowerUrl')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </label>
              <input
                id="smart-plug-rest-power-url"
                aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-power-url-label"
                type="text"
                value={restPowerUrl}
                oninput={(e) => (restPowerUrl = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restPowerUrlHint')}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label
                  id="smart-plug-rest-power-path-label"
                  for="smart-plug-rest-power-path"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restPowerPath')}
                </label>
                <input
                  id="smart-plug-rest-power-path"
                  aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-power-path-label"
                  type="text"
                  value={restPowerPath}
                  oninput={(e) => (restPowerPath = e.currentTarget.value)}
                  placeholder={$t('smartPlugs.restPathHint')}
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div>
                <label
                  id="smart-plug-rest-power-multiplier-label"
                  for="smart-plug-rest-power-multiplier"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restPowerMultiplier')}
                </label>
                <input
                  id="smart-plug-rest-power-multiplier"
                  aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-power-multiplier-label"
                  type="text"
                  value={restPowerMultiplier}
                  oninput={(e) => (restPowerMultiplier = e.currentTarget.value)}
                  placeholder="1"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
            </div>

            <!-- Energy -->
            <div>
              <label
                id="smart-plug-rest-energy-url-label"
                for="smart-plug-rest-energy-url"
                class="block text-sm text-bambu-gray mb-1"
              >
                {$t('smartPlugs.restEnergyUrl')}
                <span class="text-bambu-gray font-normal">({$t('smartPlugs.optional')})</span>
              </label>
              <input
                id="smart-plug-rest-energy-url"
                aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-energy-url-label"
                type="text"
                value={restEnergyUrl}
                oninput={(e) => (restEnergyUrl = e.currentTarget.value)}
                placeholder={$t('smartPlugs.restEnergyUrlHint')}
                class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label
                  id="smart-plug-rest-energy-path-label"
                  for="smart-plug-rest-energy-path"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restEnergyPath')}
                </label>
                <input
                  id="smart-plug-rest-energy-path"
                  aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-energy-path-label"
                  type="text"
                  value={restEnergyPath}
                  oninput={(e) => (restEnergyPath = e.currentTarget.value)}
                  placeholder={$t('smartPlugs.restPathHint')}
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div>
                <label
                  id="smart-plug-rest-energy-multiplier-label"
                  for="smart-plug-rest-energy-multiplier"
                  class="block text-sm text-bambu-gray mb-1"
                >
                  {$t('smartPlugs.restEnergyMultiplier')}
                </label>
                <input
                  id="smart-plug-rest-energy-multiplier"
                  aria-labelledby="smart-plug-rest-energy-heading smart-plug-rest-energy-multiplier-label"
                  type="text"
                  value={restEnergyMultiplier}
                  oninput={(e) => (restEnergyMultiplier = e.currentTarget.value)}
                  placeholder="1"
                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
                />
              </div>
            </div>

            <p class="text-xs text-bambu-gray">
              {$t('smartPlugs.restEnergyHint')}
            </p>
          </div>

          <!-- Test Connection -->
          {#if restStatusUrl.trim() && (maskedRest || ![restOnUrl.trim(), restOffUrl.trim()].includes(restStatusUrl.trim()))}
            {#if maskedRest}<p class="text-xs text-bambu-gray">{$t('smartPlugs.reenterRest')}</p>{/if}
            <div class="flex gap-2">
              <Button
                type="button"
                variant="secondary"
                disabled={maskedRest}
                onclick={async () => {
                  if (maskedRest) return;
                  testResult = null;
                  try {
                    const result = await api.testRESTConnection(
                      restStatusUrl.trim(), restHeaders.trim() || null, restOnUrl.trim(), restOffUrl.trim(),
                    );
                    testResult = { success: result.success };
                    if (!result.success) {
                      error = result.error || $t('smartPlugs.addSmartPlug.connectionFailed');
                    }
                  } catch {
                    testResult = { success: false };
                    error = $t('smartPlugs.addSmartPlug.connectionFailed');
                  }
                }}
                class="w-full"
              >
                <Wifi class="w-4 h-4" />
                {$t('smartPlugs.testConnection')}
              </Button>
            </div>{/if}
          {#if testResult}<div
              class={`flex items-center gap-2 text-sm ${testResult.success ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'}`}
            >
              {#if testResult.success}<CheckCircle class="w-4 h-4" />{:else}<WifiOff class="w-4 h-4" />{/if}
              {testResult.success
                ? $t('smartPlugs.connectionSuccess')
                : $t('smartPlugs.addSmartPlug.connectionFailed')}
            </div>{/if}
        </div>{/if}

      <!-- IP Address - only show for Tasmota -->
      {#if plugType === 'tasmota'}<div>
          <label for="smart-plug-tasmota-ip" class="block text-sm text-bambu-gray mb-1">
            {$t('smartPlugs.ipAddress')}
          </label>
          <div class="flex gap-2">
            <input
              id="smart-plug-tasmota-ip"
              type="text"
              value={ipAddress}
              oninput={(e) => {
                ipAddress = e.currentTarget.value;
                testResult = null;
              }}
              placeholder="192.168.1.100"
              class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
            <Button
              type="button"
              variant="secondary"
              onclick={() => testMutation.mutate()}
              disabled={!ipAddress.trim() || password.trim() === '********' || testMutation.isPending}
            >
              {#if testMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Wifi
                  class="w-4 h-4"
                />{/if}
              {$t('smartPlugs.test')}
            </Button>
          </div>
        </div>{/if}

      {#if plugType === 'tasmota' && password.trim() === '********'}
          <p class="text-sm text-bambu-gray">{$t('smartPlugs.reenterPassword', 'Re-enter the password to test the connection.')}</p>
        {/if}
      {#if plugType === 'tasmota' && testResult}<div
          class={`p-3 rounded-lg flex items-center gap-2 ${
            testResult.success
              ? 'bg-bambu-green/20 border border-bambu-green/50 text-bambu-green'
              : 'bg-red-100 dark:bg-red-500/20 border border-red-400 dark:border-red-500/50 text-red-700 dark:text-red-400'
          }`}
        >
          {#if testResult.success}
            <CheckCircle class="w-5 h-5" />
            <div>
              <p class="font-medium">{$t('smartPlugs.connectedResult')}</p>
              <p class="text-sm opacity-80">
                {#if testResult.device_name}{$t('smartPlugs.deviceLabel', {
                    name: testResult.device_name,
                  })}{/if}
                {$t('smartPlugs.stateLabel', { state: testResult.state })}
              </p>
            </div>
          {:else}
            <WifiOff class="w-5 h-5" />
            <span>{$t('smartPlugs.addSmartPlug.connectionFailed')}</span>
          {/if}
        </div>{/if}

      <!-- Name -->
      <div>
        <label for="smart-plug-name" class="block text-sm text-bambu-gray mb-1">
          {$t('smartPlugs.nameLabel')}
        </label>
        <input
          id="smart-plug-name"
          type="text"
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          placeholder={$t('smartPlugs.addSmartPlug.placeholders.plugName')}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        />
      </div>

      <!-- Authentication (optional) - only show for Tasmota -->
      {#if plugType === 'tasmota'}
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label for="smart-plug-tasmota-username" class="block text-sm text-bambu-gray mb-1">
              {$t('smartPlugs.username')}
            </label>
            <input
              id="smart-plug-tasmota-username"
              type="text"
              value={username}
              oninput={(e) => (username = e.currentTarget.value)}
              placeholder="admin"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
          </div>
          <div>
            <label for="smart-plug-tasmota-password" class="block text-sm text-bambu-gray mb-1">
              {$t('smartPlugs.password')}
            </label>
            <input
              id="smart-plug-tasmota-password"
              type="password"
              value={password}
              oninput={(e) => (password = e.currentTarget.value)}
              placeholder="********"
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
          </div>
        </div>
        <p class="text-xs text-bambu-gray -mt-2">
          {$t('smartPlugs.authHint')}
        </p>
      {/if}

      <!-- Link to Printer - not shown for MQTT plugs (monitor-only) -->
      {#if plugType !== 'mqtt'}<div>
          <label for="smart-plug-printer" class="block text-sm text-bambu-gray mb-1">
            {$t('smartPlugs.linkToPrinter')}
          </label>
          <select
            id="smart-plug-printer"
            value={printerId ?? ''}
            onchange={(e) => (printerId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          >
            <option value="">{$t('smartPlugs.noPrinter')}</option>
            {#each availablePrinters ?? [] as p (p.id)}
              <option value={p.id}>
                {p.name}
              </option>
            {/each}
          </select>
          <p class="text-xs text-bambu-gray mt-1">
            {$t('smartPlugs.linkingDescription')}
          </p>
        </div>{/if}

      <!-- Power Alerts -->
      <div class="border-t border-bambu-dark-tertiary pt-4">
        <div class="flex items-center justify-between mb-3">
          <div class="flex items-center gap-2">
            <Bell class="w-4 h-4 text-bambu-green" />
            <label for="smart-plug-power-alerts" class="text-white font-medium">
              {$t('smartPlugs.powerAlerts')}
            </label>
          </div>
          <label class="relative inline-flex items-center cursor-pointer">
            <input
              id="smart-plug-power-alerts"
              type="checkbox"
              checked={powerAlertEnabled}
              onchange={(e) => (powerAlertEnabled = e.currentTarget.checked)}
              class="sr-only peer"
            />
            <div
              class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
            ></div>
          </label>
        </div>
        {#if powerAlertEnabled}<div class="space-y-3">
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label for="smart-plug-alert-above" class="block text-sm text-bambu-gray mb-1">
                  {$t('smartPlugs.alertAbove')}
                </label>
                <input
                  id="smart-plug-alert-above"
                  type="number"
                  value={powerAlertHigh}
                  oninput={(e) => (powerAlertHigh = e.currentTarget.value)}
                  placeholder="e.g. 200"
                  min="0"
                  max="5000"
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div>
                <label for="smart-plug-alert-below" class="block text-sm text-bambu-gray mb-1">
                  {$t('smartPlugs.alertBelow')}
                </label>
                <input
                  id="smart-plug-alert-below"
                  type="number"
                  value={powerAlertLow}
                  oninput={(e) => (powerAlertLow = e.currentTarget.value)}
                  placeholder="e.g. 10"
                  min="0"
                  max="5000"
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                />
              </div>
            </div>
            <p class="text-xs text-bambu-gray">
              {$t('smartPlugs.alertDescription')}
            </p>
          </div>{/if}
      </div>

      <!-- Schedule - not shown for MQTT plugs (monitor-only) -->
      {#if plugType !== 'mqtt'}<div class="border-t border-bambu-dark-tertiary pt-4">
          <div class="flex items-center justify-between mb-3">
            <div class="flex items-center gap-2">
              <Clock class="w-4 h-4 text-bambu-green" />
              <label for="smart-plug-daily-schedule" class="text-white font-medium">
                {$t('smartPlugs.dailySchedule')}
              </label>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                id="smart-plug-daily-schedule"
                type="checkbox"
                checked={scheduleEnabled}
                onchange={(e) => (scheduleEnabled = e.currentTarget.checked)}
                class="sr-only peer"
              />
              <div
                class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>
          {#if scheduleEnabled}<div class="space-y-3">
              <div class="grid grid-cols-2 gap-3">
                <div>
                  <label for="smart-plug-turn-on-at" class="block text-sm text-bambu-gray mb-1">
                    {$t('smartPlugs.turnOnAt')}
                  </label>
                  <input
                    id="smart-plug-turn-on-at"
                    type="time"
                    value={scheduleOnTime}
                    oninput={(e) => (scheduleOnTime = e.currentTarget.value)}
                    class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                  />
                </div>
                <div>
                  <label for="smart-plug-turn-off-at" class="block text-sm text-bambu-gray mb-1">
                    {$t('smartPlugs.turnOffAt')}
                  </label>
                  <input
                    id="smart-plug-turn-off-at"
                    type="time"
                    value={scheduleOffTime}
                    oninput={(e) => (scheduleOffTime = e.currentTarget.value)}
                    class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                  />
                </div>
              </div>
              <p class="text-xs text-bambu-gray">
                {$t('smartPlugs.scheduleDescription')}
              </p>
            </div>{/if}
        </div>{/if}

      <!-- Switchbar Visibility -->
      <div class="border-t border-bambu-dark-tertiary pt-4">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <LayoutGrid class="w-4 h-4 text-bambu-green" />
            <div>
              <label for="smart-plug-show-in-switchbar" class="text-white font-medium">
                {$t('smartPlugs.showInSwitchbar')}
              </label>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.quickAccessSidebar')}</p>
            </div>
          </div>
          <label class="relative inline-flex items-center cursor-pointer">
            <input
              id="smart-plug-show-in-switchbar"
              type="checkbox"
              checked={showInSwitchbar}
              onchange={(e) => (showInSwitchbar = e.currentTarget.checked)}
              class="sr-only peer"
            />
            <div
              class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
            ></div>
          </label>
        </div>
      </div>

      <!-- Printer Card Visibility - only for HA entities -->
      {#if plugType === 'homeassistant'}<div class="border-t border-bambu-dark-tertiary pt-4">
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <Eye class="w-4 h-4 text-bambu-green" />
              <div>
                <label for="smart-plug-show-on-printer-card" class="text-white font-medium">
                  {$t('smartPlugs.showOnPrinterCard')}
                </label>
                <p class="text-xs text-bambu-gray">{$t('smartPlugs.displayOnPrinterCard')}</p>
              </div>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                id="smart-plug-show-on-printer-card"
                type="checkbox"
                checked={showOnPrinterCard}
                onchange={(e) => (showOnPrinterCard = e.currentTarget.checked)}
                class="sr-only peer"
              />
              <div
                class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>
        </div>{/if}

      <!-- Actions -->
      <div class="flex gap-3 pt-2">
        <Button type="button" variant="secondary" onclick={onClose} class="flex-1">
          {$t('smartPlugs.cancel')}
        </Button>
        <Button type="submit" disabled={isPending} class="flex-1">
          {#if isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Save class="w-4 h-4" />{/if}
          {isEditing ? $t('smartPlugs.save') : $t('smartPlugs.add')}
        </Button>
      </div>
    </form>
</Modal>
