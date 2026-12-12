<script lang="ts">
  import { spoolbuddyApi } from '../../api/client';
  import ScaleCalibration from './inventory/ScaleCalibration.svelte';
  import { createQuery } from './inventory/query.svelte';
  import { kiosk } from './inventory/kiosk.svelte';
  import { navigate } from '../router';
  import { t as translations } from '../i18n';

  const sbState = $derived(kiosk.sbState);
  const t = $derived($translations);
  const devicesQuery = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: () => spoolbuddyApi.getDevices(),
    refetchInterval: 10000,
  }));
  const { data: devices = [] } = $derived(devicesQuery.current);
  const device = $derived.by(() => {
    if (sbState.weightDeviceId && sbState.weightDeviceId !== sbState.deviceId) return undefined;
    if (sbState.deviceId) return devices.find(d => d.device_id === sbState.deviceId);
    // A single saved scale can show its settings before its first live reading.
    return devices.length === 1 ? devices[0] : undefined;
  });
  const ownSample = $derived(device && sbState.weightDeviceId === device.device_id);
</script>

<div class="h-full flex flex-col p-4">
  <div class="flex items-center gap-3 mb-4">
    <button
      aria-label={t('common.back', 'Back')}
      onclick={() => navigate('/spoolbuddy/settings')}
      class="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-200 hover:bg-zinc-800 transition-colors"
    >
      <svg class="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
        <path stroke-linecap="round" stroke-linejoin="round" d="M15 19l-7-7 7-7" />
      </svg>
    </button>
    <h1 class="text-xl font-semibold text-zinc-100">
      {t('spoolbuddy.settings.scaleCalibration', 'Scale Calibration')}
    </h1>
  </div>
  <div class="flex-1 min-h-0 overflow-y-auto">
    {#if !device}<div class="flex items-center justify-center h-32">
        <div class="text-center text-zinc-500">
          <p class="text-sm">{t('spoolbuddy.settings.noDevice', 'No SpoolBuddy device found')}</p>
        </div>
      </div>{:else}{#key device.device_id}<ScaleCalibration
        {device}
        weight={ownSample ? sbState.weight : null}
        weightStable={!!ownSample && sbState.weightStable}
        rawAdc={ownSample ? sbState.rawAdc : null}
      />{/key}{/if}
  </div>
</div>
