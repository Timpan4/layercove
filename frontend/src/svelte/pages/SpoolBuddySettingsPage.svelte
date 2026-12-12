<script lang="ts">
  import { spoolbuddyApi } from '../../api/client';
  import DeviceTab from './inventory/DeviceTab.svelte';
  import DisplayTab from './inventory/DisplayTab.svelte';
  import ScaleTab from './inventory/ScaleTab.svelte';
  import UpdatesTab from './inventory/UpdatesTab.svelte';
  import SystemTab from './inventory/SystemTab.svelte';
  import { createQuery } from './inventory/query.svelte';
  import { kiosk } from './inventory/kiosk.svelte';
  import { t as translations } from '../i18n';
  import { type SettingsTab } from './inventory/SpoolBuddySettingsPageTypes';

  const sbState = $derived(kiosk.sbState);
  function setDisplayBrightness(brightness: number) {
    kiosk.displayBrightness = brightness;
  }
  const t = $derived($translations);
  let activeTab = $state.raw<SettingsTab>('device');
  const devicesQuery = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: () => spoolbuddyApi.getDevices(),
    refetchInterval: 10000,
  }));
  const { data: devices = [] } = $derived(devicesQuery.current);
  const device = $derived(sbState.deviceId
    ? devices.find((d) => d.device_id === sbState.deviceId)
    : devices.length === 1 ? devices[0] : undefined);
  const ownSample = $derived(device && sbState.weightDeviceId === device.device_id);
  const tabs: { id: SettingsTab; label: string }[] = $derived([
    { id: 'device', label: t('spoolbuddy.settings.tabDevice', 'Device') },
    { id: 'display', label: t('spoolbuddy.settings.tabDisplay', 'Display') },
    { id: 'scale', label: t('spoolbuddy.settings.tabScale', 'Scale') },
    { id: 'updates', label: t('spoolbuddy.settings.tabUpdates', 'Updates') },
    { id: 'system', label: t('spoolbuddy.settings.tabSystem', 'System') },
  ]);
</script>

<div class="h-full flex flex-col p-4">
  <h1 class="text-xl font-semibold text-zinc-100 mb-3">
    {t('spoolbuddy.nav.settings', 'Settings')}
  </h1>

  <div class="flex gap-1 bg-zinc-800/50 rounded-lg p-1 mb-4">
    {#each tabs as tab (tab.id)}
      <button
        onclick={() => (activeTab = tab.id)}
        class={`flex-1 px-2 py-2 rounded-md text-sm font-medium transition-colors min-h-[36px] ${
          activeTab === tab.id ? 'bg-zinc-700 text-zinc-100' : 'text-zinc-500 hover:text-zinc-300'
        }`}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <div class="flex-1 min-h-0 overflow-y-auto">
    {#if devicesQuery.current.isPending}
      <p role="status">{t('common.loading')}</p>
    {:else if devicesQuery.current.isError}
      <div role="alert">{devicesQuery.current.error.message}
        <button onclick={() => void devicesQuery.current.refetch()}>{t('common.retry')}</button>
      </div>
    {:else if !device}<div class="flex items-center justify-center h-32">
        <div class="text-center text-zinc-500">
          <p class="text-sm">{t('spoolbuddy.settings.noDevice', 'No SpoolBuddy device found')}</p>
        </div>
      </div>{:else}
      {#key device.device_id}
        {#if activeTab === 'device'}<DeviceTab {device} />{/if}
        {#if activeTab === 'display'}<DisplayTab {device} onBrightnessChange={setDisplayBrightness} />{/if}
        {#if activeTab === 'scale'}<ScaleTab
            {device}
            weight={ownSample ? sbState.weight : null}
            weightStable={!!ownSample && sbState.weightStable}
            rawAdc={ownSample ? sbState.rawAdc : null}
          />{/if}
        {#if activeTab === 'updates'}<UpdatesTab {device} />{/if}
        {#if activeTab === 'system'}<SystemTab {device} />{/if}
      {/key}
    {/if}
  </div>
</div>
