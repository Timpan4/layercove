<script lang="ts">
  import {
    Plug,
    Power,
    PowerOff,
    Loader2,
    Trash2,
    Settings2,
    Thermometer,
    Clock,
    Wifi,
    WifiOff,
    Edit2,
    Bell,
    Calendar,
    LayoutGrid,
    ExternalLink,
    Home,
    Radio,
    Eye,
    Globe,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { untrack } from 'svelte';
  import { type SmartPlug, type SmartPlugStatus, type SmartPlugUpdate } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface SmartPlugCardProps {
    onStatus?: (id: number, status: SmartPlugStatus | undefined) => void;
    plug: SmartPlug;
    onEdit: (plug: SmartPlug) => void;
  }

  let { plug, onEdit, onStatus }: SmartPlugCardProps = $props();

  let showDeleteConfirm = $state(false);

  let showPowerOnConfirm = $state(false);

  let showPowerOffConfirm = $state(false);

  let isExpanded = $state(false);

  // Fetch current status
  const statusRequest = createQuery(() => ({
    queryKey: ['smart-plug-status', plug.id],
    queryFn: () => api.getSmartPlugStatus(plug.id),
    refetchInterval: plug.enabled ? 10_000 : 30_000,
  }));
  const { data: status, isLoading: statusLoading } = $derived(statusRequest.current);

  $effect(() => {
    onStatus?.(plug.id, status);
  });

  // Fetch printers for linking
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  const linkedPrinter = $derived(printers?.find((p) => p.id === plug.printer_id));

  // Control mutation with optimistic updates
  const controlMutation = mutation({
    mutationFn: (action: 'on' | 'off' | 'toggle') => api.controlSmartPlug(plug.id, action),
    onMutate: async (action) => {
      // Cancel any outgoing refetches
      await queryClient.cancelQueries({ queryKey: ['smart-plug-status', plug.id] });

      // Snapshot the previous value
      const previousStatus = queryClient.getQueryData(['smart-plug-status', plug.id]);

      // Optimistically update to the new value
      const newState =
        action === 'on' ? 'ON' : action === 'off' ? 'OFF' : status?.state === 'ON' ? 'OFF' : 'ON';
      queryClient.setQueryData(['smart-plug-status', plug.id], (old: typeof status) => ({
        ...old,
        state: newState,
      }));

      return { previousStatus };
    },
    onError: (_err, action, context) => {
      // Rollback on error
      if (context && typeof context === 'object' && 'previousStatus' in context && context.previousStatus) {
        queryClient.setQueryData(['smart-plug-status', plug.id], context.previousStatus);
      }
      showToast($t('smartPlugs.failedToTurn', { action, name: plug.name }), 'error');
    },
    onSettled: () => {
      // Refetch after a short delay to get actual state
      setTimeout(() => {
        queryClient.invalidateQueries({ queryKey: ['smart-plug-status', plug.id] });
        queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      }, 1000);
    },
  });

  // Serialize automation changes for this plug.
  const updateMutation = mutation({
    scope: { id: untrack(() => `smart-plug-${plug.id}`) },
    mutationFn: (data: SmartPlugUpdate) => api.updateSmartPlug(plug.id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      // Also invalidate printer-specific smart plug queries to keep PrintersPage in sync
      if (plug.printer_id) {
        queryClient.invalidateQueries({ queryKey: ['smartPlugByPrinter', plug.printer_id] });
        queryClient.invalidateQueries({ queryKey: ['scriptPlugsByPrinter', plug.printer_id] });
      }
    },
  });

  // Delete mutation
  const deleteMutation = mutation({
    mutationFn: () => api.deleteSmartPlug(plug.id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      queryClient.invalidateQueries({ queryKey: ['smartPlugByPrinter', plug.printer_id] });
      if (plug.printer_id) {
        queryClient.invalidateQueries({ queryKey: ['scriptPlugsByPrinter', plug.printer_id] });
      }
    },
  });

  const isOn = $derived(status?.state === 'ON');

  // For MQTT plugs, consider reachable if we have power data (even if backend says not reachable)
  const hasMqttData = $derived(
    plug.plug_type === 'mqtt' && status?.energy?.power !== null && status?.energy?.power !== undefined,
  );

  const isReachable = $derived((status?.reachable ?? false) || hasMqttData);

  const isPending = $derived(controlMutation.isPending);

  const getAdminUrl = () =>
    plug.plug_type === 'tasmota' && plug.ip_address ? `http://${plug.ip_address}/` : null;

  function commitNumber(input: HTMLInputElement, key: 'off_delay_minutes' | 'off_temp_threshold' | 'off_delay_after_drying_minutes') {
    if (!input.validity.valid || !Number.isInteger(input.valueAsNumber)) {
      input.value = String(plug[key]);
      return;
    }
    if (input.valueAsNumber !== plug[key]) updateMutation.mutate({ [key]: input.valueAsNumber });
  }

  const adminUrl = $derived(getAdminUrl());
</script>

<Card className="relative">
  <CardContent className="p-4">
    <!-- Header Row -->
    <div class="flex items-start justify-between gap-2 mb-3">
      <div class="flex items-center gap-3 min-w-0 flex-1">
        <div
          class={`p-2 rounded-lg flex-shrink-0 ${
            plug.plug_type === 'mqtt'
              ? isReachable
                ? 'bg-teal-100 dark:bg-teal-500/20'
                : 'bg-red-100 dark:bg-red-500/20'
              : isReachable
                ? isOn
                  ? 'bg-bambu-green/20'
                  : 'bg-bambu-dark'
                : 'bg-red-100 dark:bg-red-500/20'
          }`}
        >
          {#if plug.plug_type === 'mqtt'}<Radio
              class={`w-5 h-5 ${isReachable ? 'text-teal-600 dark:text-teal-400' : 'text-red-600 dark:text-red-400'}`}
            />{:else}{#if plug.plug_type === 'homeassistant'}<Home
                class={`w-5 h-5 ${isReachable ? (isOn ? 'text-bambu-green' : 'text-bambu-gray') : 'text-red-600 dark:text-red-400'}`}
              />{:else}{#if plug.plug_type === 'rest'}<Globe
                  class={`w-5 h-5 ${isReachable ? (isOn ? 'text-bambu-green' : 'text-bambu-gray') : 'text-red-600 dark:text-red-400'}`}
                />{:else}<Plug
                  class={`w-5 h-5 ${isReachable ? (isOn ? 'text-bambu-green' : 'text-bambu-gray') : 'text-red-600 dark:text-red-400'}`}
                />{/if}{/if}{/if}
        </div>
        <div class="min-w-0">
          <h3 class="font-medium text-white truncate">{plug.name}</h3>
          <p
            class="text-sm text-bambu-gray truncate"
            title={plug.plug_type === 'mqtt'
              ? (plug.mqtt_topic ?? undefined)
              : plug.plug_type === 'homeassistant'
                ? (plug.ha_entity_id ?? undefined)
                : plug.plug_type === 'rest'
                  ? (plug.rest_on_url ?? plug.rest_off_url ?? undefined)
                  : (plug.ip_address ?? undefined)}
          >
            {plug.plug_type === 'mqtt'
              ? plug.mqtt_topic
              : plug.plug_type === 'homeassistant'
                ? plug.ha_entity_id
                : plug.plug_type === 'rest'
                  ? plug.rest_on_url || plug.rest_off_url
                  : plug.ip_address}
          </p>
        </div>
      </div>

      <!-- Status indicator -->
      <div class="flex flex-col items-end gap-1 flex-shrink-0">
        {#if statusLoading}<Loader2
            class="w-4 h-4 text-bambu-gray animate-spin"
          />{:else}{#if plug.plug_type === 'mqtt'}<div
              class="flex items-center gap-1.5 text-sm whitespace-nowrap"
            >
              <span
                class="px-1.5 py-0.5 bg-teal-100 dark:bg-teal-500/20 text-teal-700 dark:text-teal-400 text-[10px] font-medium rounded flex-shrink-0"
              >
                MQTT
              </span>
              {#if isReachable}<span class="text-status-ok">✓</span>{/if}
            </div>{:else}{#if plug.plug_type === 'homeassistant'}<div class="flex items-center gap-1 text-sm">
                <span
                  class="px-1 py-0.5 bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 text-[10px] font-medium rounded"
                >
                  HA
                </span>
                <span
                  class={isReachable ? (isOn ? 'text-status-ok' : 'text-bambu-gray') : 'text-status-error'}
                >
                  {isReachable ? status?.state || '?' : $t('smartPlugs.offline')}
                </span>
              </div>{:else}{#if plug.plug_type === 'rest'}<div class="flex items-center gap-1 text-sm">
                  <span
                    class="px-1 py-0.5 bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-400 text-[10px] font-medium rounded"
                  >
                    REST
                  </span>
                  <span
                    class={isReachable ? (isOn ? 'text-status-ok' : 'text-bambu-gray') : 'text-status-error'}
                  >
                    {isReachable ? status?.state || '?' : $t('smartPlugs.offline')}
                  </span>
                </div>{:else}{#if isReachable}<div class="flex items-center gap-1 text-sm">
                    <Wifi class="w-4 h-4 text-status-ok" />
                    <span class={isOn ? 'text-status-ok' : 'text-bambu-gray'}>
                      {status?.state || $t('smartPlugs.unknown')}
                    </span>
                  </div>{:else}<div class="flex items-center gap-1 text-sm text-status-error">
                    <WifiOff class="w-4 h-4" />
                    <span>{$t('smartPlugs.offline')}</span>
                  </div>{/if}{/if}{/if}{/if}{/if}
        <!-- Admin page link - only for Tasmota -->
        {#if adminUrl}<a
            href={adminUrl}
            target="_blank"
            rel="noopener noreferrer"
            class="flex items-center gap-1 px-2 py-0.5 bg-bambu-dark hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white text-xs rounded-full transition-colors"
            title={$t('smartPlugs.openPlugAdminPage')}
          >
            <ExternalLink class="w-3 h-3" />
            {$t('smartPlugs.admin')}
          </a>{/if}
      </div>
    </div>

    <!-- Linked Printer -->
    {#if linkedPrinter}<div class="mb-3 px-2 py-1.5 bg-bambu-dark rounded-lg">
        <span class="text-xs text-bambu-gray">{$t('smartPlugs.linkedTo')} </span>
        <span class="text-sm text-white">{linkedPrinter.name}</span>
      </div>{/if}

    <!-- Feature Badges -->
    {#if plug.power_alert_enabled || plug.schedule_enabled || plug.plug_type === 'mqtt'}<div
        class="flex flex-wrap gap-1.5 mb-3"
      >
        {#if plug.plug_type === 'mqtt'}<span
            class="flex items-center gap-1 px-2 py-0.5 bg-teal-100 dark:bg-teal-500/20 text-teal-700 dark:text-teal-400 text-xs rounded-full"
          >
            <Eye class="w-3 h-3" />
            {$t('smartPlugs.monitorOnly')}
          </span>{/if}
        {#if plug.power_alert_enabled}<span
            class="flex items-center gap-1 px-2 py-0.5 bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 text-xs rounded-full"
          >
            <Bell class="w-3 h-3" />
            {$t('smartPlugs.alerts')}
          </span>{/if}
        {#if plug.schedule_enabled}<span
            class="flex items-center gap-1 px-2 py-0.5 bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 text-xs rounded-full"
          >
            <Calendar class="w-3 h-3" />
            {plug.schedule_on_time && plug.schedule_off_time
              ? `${plug.schedule_on_time} - ${plug.schedule_off_time}`
              : plug.schedule_on_time
                ? $t('smartPlugs.scheduleOn', { time: plug.schedule_on_time })
                : $t('smartPlugs.scheduleOff', { time: plug.schedule_off_time })}
          </span>{/if}
      </div>{/if}

    <!-- Quick Controls - hidden for MQTT plugs (monitor-only) -->
    {#if plug.plug_type !== 'mqtt'}<div class="flex gap-2 mb-3">
        <Button
          size="sm"
          variant={isOn ? 'primary' : 'secondary'}
          disabled={!isReachable || isPending}
          onclick={() => (showPowerOnConfirm = true)}
          class="flex-1"
        >
          {#if isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Power class="w-4 h-4" />{/if}
          {$t('smartPlugs.on')}
        </Button>
        <Button
          size="sm"
          variant={!isOn ? 'primary' : 'secondary'}
          disabled={!isReachable || isPending}
          onclick={() => (showPowerOffConfirm = true)}
          class="flex-1"
        >
          {#if isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<PowerOff class="w-4 h-4" />{/if}
          {$t('smartPlugs.off')}
        </Button>
      </div>{/if}

    <!-- Energy display for MQTT plugs -->
    {#if plug.plug_type === 'mqtt' && status?.energy}<div
        class="flex gap-2 mb-3 px-3 py-2 bg-bambu-dark rounded-lg"
      >
        {#if status.energy.power !== null && status.energy.power !== undefined}<div
            class="flex-1 text-center"
          >
            <p class="text-lg font-semibold text-white">{Math.round(status.energy.power)}W</p>
            <p class="text-xs text-bambu-gray">{$t('smartPlugs.power')}</p>
          </div>{/if}
        {#if status.energy.today !== null && status.energy.today !== undefined}<div
            class="flex-1 text-center border-l border-bambu-dark-tertiary"
          >
            <p class="text-lg font-semibold text-white">{status.energy.today.toFixed(3)}</p>
            <p class="text-xs text-bambu-gray">{$t('smartPlugs.kwhToday')}</p>
          </div>{/if}
      </div>{/if}

    <!-- Toggle Settings Panel -->
    <button
      onclick={() => (isExpanded = !isExpanded)}
      class="w-full flex items-center justify-between py-2 text-sm text-bambu-gray hover:text-white transition-colors"
    >
      <span class="flex items-center gap-2">
        <Settings2 class="w-4 h-4" />
        {plug.plug_type === 'mqtt' ? $t('smartPlugs.settings') : $t('smartPlugs.automationSettings')}
      </span>
      <span>{isExpanded ? '-' : '+'}</span>
    </button>

    <!-- Expanded Settings -->
    {#if isExpanded}<div class="pt-3 border-t border-bambu-dark-tertiary space-y-4">
        <!-- Show in Switchbar Toggle -->
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <LayoutGrid class="w-4 h-4 text-bambu-green" />
            <div>
              <p class="text-sm text-white">{$t('smartPlugs.showInSwitchbar')}</p>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.quickAccessSidebar')}</p>
            </div>
          </div>
          <label class="relative inline-flex items-center cursor-pointer">
            <input
              type="checkbox"
              checked={plug.show_in_switchbar}
              onchange={(e) => updateMutation.mutate({ show_in_switchbar: e.currentTarget.checked })}
              class="sr-only peer"
            />
            <div
              class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
            ></div>
          </label>
        </div>

        <!-- Automation controls - only for controllable plugs (not MQTT) -->
        {#if plug.plug_type !== 'mqtt'}
          <!-- Enabled Toggle -->
          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('smartPlugs.enabled')}</p>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.enableAutomation')}</p>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                type="checkbox"
                checked={plug.enabled}
                onchange={(e) => updateMutation.mutate({ enabled: e.currentTarget.checked })}
                class="sr-only peer"
              />
              <div
                class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>

          <!-- Auto On -->
          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('smartPlugs.autoOn')}</p>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.autoOnDescription')}</p>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                type="checkbox"
                checked={plug.auto_on}
                onchange={(e) => updateMutation.mutate({ auto_on: e.currentTarget.checked })}
                class="sr-only peer"
              />
              <div
                class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>

          <!-- Auto Off -->
          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('smartPlugs.autoOff')}</p>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.autoOffDescription')}</p>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                type="checkbox"
                checked={plug.auto_off}
                onchange={(e) => updateMutation.mutate({ auto_off: e.currentTarget.checked })}
                class="sr-only peer"
              />
              <div
                class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>

          <!-- Auto Off Persistent -->
          {#if plug.auto_off}<div
              class="flex items-center justify-between pl-4 border-l-2 border-bambu-dark-tertiary"
            >
              <div>
                <p class="text-sm text-white">{$t('smartPlugs.autoOffPersistent')}</p>
                <p class="text-xs text-bambu-gray">{$t('smartPlugs.autoOffPersistentDescription')}</p>
              </div>
              <label class="relative inline-flex items-center cursor-pointer">
                <input
                  type="checkbox"
                  checked={plug.auto_off_persistent}
                  onchange={(e) => updateMutation.mutate({ auto_off_persistent: e.currentTarget.checked })}
                  class="sr-only peer"
                />
                <div
                  class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
                ></div>
              </label>
            </div>{/if}

          <!-- Delay Mode -->
          {#if plug.auto_off}<div class="space-y-3 pl-4 border-l-2 border-bambu-dark-tertiary">
              <div>
                <p class="text-sm text-white mb-2">{$t('smartPlugs.turnOffDelayMode')}</p>
                <div class="flex gap-2">
                  <button
                    onclick={() => updateMutation.mutate({ off_delay_mode: 'time' })}
                    class={`flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg text-sm transition-colors ${
                      plug.off_delay_mode === 'time'
                        ? 'bg-bambu-green text-white'
                        : 'bg-bambu-dark text-bambu-gray hover:text-white'
                    }`}
                  >
                    <Clock class="w-4 h-4" />
                    {$t('smartPlugs.time')}
                  </button>
                  <button
                    onclick={() => updateMutation.mutate({ off_delay_mode: 'temperature' })}
                    class={`flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg text-sm transition-colors ${
                      plug.off_delay_mode === 'temperature'
                        ? 'bg-bambu-green text-white'
                        : 'bg-bambu-dark text-bambu-gray hover:text-white'
                    }`}
                  >
                    <Thermometer class="w-4 h-4" />
                    {$t('smartPlugs.temp')}
                  </button>
                </div>
              </div>

              {#if plug.off_delay_mode === 'time'}<div>
                  <label for={`settings-delay-minutes-${plug.id}`} class="block text-xs text-bambu-gray mb-1">
                    {$t('smartPlugs.delayMinutes')}
                  </label>
                  <input
                    id={`settings-delay-minutes-${plug.id}`}
                    type="number"
                    min="1"
                    max="60"
                    value={plug.off_delay_minutes}
                  onchange={(e) => commitNumber(e.currentTarget, 'off_delay_minutes')}
                    class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                  />
                </div>{:else}<div>
                  <label
                    for={`settings-temp-threshold-${plug.id}`}
                    class="block text-xs text-bambu-gray mb-1"
                  >
                    {$t('smartPlugs.tempThreshold')}
                  </label>
                  <input
                    id={`settings-temp-threshold-${plug.id}`}
                    type="number"
                    min="30"
                    max="100"
                    value={plug.off_temp_threshold}
                  onchange={(e) => commitNumber(e.currentTarget, 'off_temp_threshold')}
                    class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                  />
                  <p class="text-xs text-bambu-gray mt-1">{$t('smartPlugs.tempThresholdDescription')}</p>
                </div>{/if}
            </div>{/if}

          <!-- Auto Off After Drying (#1349) — independent of the
                  print-finish auto-off above. Uses its own delay because
                  the AMS chamber is hot post-cycle and users often want
                  more cooldown than the print-finish default. Fires when
                  any AMS attached to the linked printer finishes a dry
                  cycle. -->
          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('smartPlugs.autoOffAfterDrying')}</p>
              <p class="text-xs text-bambu-gray">{$t('smartPlugs.autoOffAfterDryingDescription')}</p>
            </div>
            <label class="relative inline-flex items-center cursor-pointer">
              <input
                type="checkbox"
                checked={plug.auto_off_after_drying}
                onchange={(e) => updateMutation.mutate({ auto_off_after_drying: e.currentTarget.checked })}
                class="sr-only peer"
              />
              <div
                class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
              ></div>
            </label>
          </div>

          {#if plug.auto_off_after_drying}<div class="pl-4 border-l-2 border-bambu-dark-tertiary">
              <label
                for={`settings-delay-after-drying-minutes-${plug.id}`}
                class="block text-xs text-bambu-gray mb-1"
              >
                {$t('smartPlugs.delayAfterDryingMinutes')}
              </label>
              <input
                id={`settings-delay-after-drying-minutes-${plug.id}`}
                type="number"
                min="0"
                max="120"
                value={plug.off_delay_after_drying_minutes}
                onchange={(e) => commitNumber(e.currentTarget, 'off_delay_after_drying_minutes')}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
              />
            </div>{/if}
        {/if}

        <!-- Action Buttons -->
        <div class="flex gap-2 pt-2">
          <Button size="sm" variant="secondary" onclick={() => onEdit(plug)} class="flex-1">
            <Edit2 class="w-4 h-4" />
            {$t('smartPlugs.edit')}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onclick={() => (showDeleteConfirm = true)}
            class="text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300"
          >
            <Trash2 class="w-4 h-4" />
          </Button>
        </div>
      </div>{/if}
  </CardContent>
</Card>

<!-- Delete Confirmation -->
{#if showDeleteConfirm}<ConfirmModal
    title={$t('smartPlugs.deleteSmartPlug')}
    message={$t('smartPlugs.deleteConfirm', { name: plug.name })}
    confirmText={$t('smartPlugs.delete')}
    variant="danger"
    onConfirm={() => {
      deleteMutation.mutate();
      showDeleteConfirm = false;
    }}
    onCancel={() => (showDeleteConfirm = false)}
  />{/if}

<!-- Power On Confirmation -->
{#if showPowerOnConfirm}<ConfirmModal
    title={$t('smartPlugs.turnOnSmartPlug')}
    message={$t('smartPlugs.turnOnConfirm', { name: plug.name })}
    confirmText={$t('smartPlugs.turnOn')}
    variant="default"
    onConfirm={() => {
      controlMutation.mutate('on');
      showPowerOnConfirm = false;
    }}
    onCancel={() => (showPowerOnConfirm = false)}
  />{/if}

<!-- Power Off Confirmation -->
{#if showPowerOffConfirm}<ConfirmModal
    title={$t('smartPlugs.turnOffSmartPlug')}
    message={$t('smartPlugs.turnOffConfirm', { name: plug.name })}
    confirmText={$t('smartPlugs.turnOff')}
    variant="danger"
    onConfirm={() => {
      controlMutation.mutate('off');
      showPowerOffConfirm = false;
    }}
    onCancel={() => (showPowerOffConfirm = false)}
  />{/if}
