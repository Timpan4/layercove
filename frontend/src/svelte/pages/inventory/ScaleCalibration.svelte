<script lang="ts">
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import { t as translations } from '../../i18n';

  let {
    device,
    weight,
    weightStable,
    rawAdc,
  }: {
    device: SpoolBuddyDevice;
    weight: number | null;
    weightStable: boolean;
    rawAdc: number | null;
  } = $props();
  const t = $derived($translations);
  let calibrating = $state.raw(false);
  let calStep = $state.raw<'idle' | 'tare' | 'weight'>('idle');
  let knownWeight = $state.raw('500');
  let tareRawAdc = $state.raw<number | null>(null);
  let taring = $state.raw(false);
  const numpadPress = (key: string) => {
    if (key === 'backspace') {
      knownWeight = knownWeight.slice(0, -1) || '';
    } else if (key === '.' && !knownWeight.includes('.')) {
      knownWeight = knownWeight + '.';
    } else if (key >= '0' && key <= '9') {
      knownWeight = knownWeight === '0' ? key : knownWeight + key;
    }
  };
  const handleTare = async () => {
    taring = true;
    try {
      await spoolbuddyApi.tare(device.device_id);
    } catch (e) {
      console.error('Failed to tare:', e);
    } finally {
      taring = false;
    }
  };
  const startCalibration = () => {
    calStep = 'tare';
  };
  const handleCalStep = async () => {
    if (calStep === 'tare') {
      calibrating = true;
      try {
        // Capture raw ADC before taring — this is our zero reference
        tareRawAdc = rawAdc;
        await spoolbuddyApi.tare(device.device_id);
        calStep = 'weight';
      } catch (e) {
        console.error('Failed to tare:', e);
      } finally {
        calibrating = false;
      }
    } else if (calStep === 'weight') {
      const weightNum = parseFloat(knownWeight);
      if (rawAdc === null || !weightNum || weightNum <= 0) return;
      calibrating = true;
      try {
        await spoolbuddyApi.setCalibrationFactor(
          device.device_id,
          weightNum,
          rawAdc,
          tareRawAdc ?? undefined,
        );
        calStep = 'idle';
      } catch (e) {
        console.error('Failed to calibrate:', e);
      } finally {
        calibrating = false;
      }
    }
  };
</script>

<div class="space-y-4">
  <div class="bg-zinc-800 rounded-lg p-4">
    <div class="flex items-center justify-between">
      <span class="text-sm text-zinc-400">{t('spoolbuddy.settings.currentWeight', 'Current weight')}</span>
      <div class="flex items-center gap-2">
        <div
          class={`w-2 h-2 rounded-full ${weightStable ? 'bg-green-500' : 'bg-amber-500 animate-pulse'}`}
        ></div>
        <span class="text-lg font-mono text-zinc-200">
          {weight !== null ? `${weight.toFixed(1)} g` : '-- g'}
        </span>
      </div>
    </div>

    <div class="grid grid-cols-2 gap-4 mt-3 text-xs">
      <div class="flex justify-between">
        <span class="text-zinc-500">{t('spoolbuddy.settings.tareOffset', 'Tare offset')}</span>
        <span class="text-zinc-400 font-mono">{device.tare_offset}</span>
      </div>
      <div class="flex justify-between">
        <span class="text-zinc-500">{t('spoolbuddy.settings.calFactor', 'Cal. factor')}</span>
        <span class="text-zinc-400 font-mono">{device.calibration_factor.toFixed(2)}</span>
      </div>
    </div>
  </div>

  {#if calStep === 'idle'}<div class="flex gap-2">
      <button
        onclick={handleTare}
        disabled={taring}
        class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-200 hover:bg-zinc-600 disabled:opacity-40 transition-colors min-h-[44px]"
      >
        {taring ? '...' : t('spoolbuddy.weight.tare', 'Tare')}
      </button>
      <button
        onclick={startCalibration}
        class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 transition-colors min-h-[44px]"
      >
        {t('spoolbuddy.weight.calibrate', 'Calibrate')}
      </button>
    </div>{:else}<div class="bg-zinc-800 border border-zinc-700 rounded-lg p-3 space-y-2">
      <div class="text-sm font-medium text-zinc-200">
        {calStep === 'tare'
          ? t('spoolbuddy.settings.calStep1', 'Step 1: Remove all items from the scale')
          : t('spoolbuddy.settings.calStep2', 'Step 2: Place known weight on scale')}
      </div>
      {#if calStep === 'weight'}<div class="space-y-1.5">
          <div class="flex items-center gap-2">
            <span class="text-xs text-zinc-400"
              >{t('spoolbuddy.settings.knownWeight', 'Known weight (g)')}</span
            >
            <div
              class="flex-1 bg-zinc-900 border border-zinc-600 rounded px-3 py-1.5 text-right text-base font-mono text-zinc-100"
            >
              {knownWeight || '0'}<span class="text-zinc-500 ml-1">g</span>
            </div>
          </div>
          <div class="grid grid-cols-4 gap-1">
            {#each ['7', '8', '9', 'backspace', '4', '5', '6', '.', '1', '2', '3', '0'] as key (key)}
              <button
                onclick={() => numpadPress(key)}
                class={`py-2 rounded text-sm font-medium transition-colors min-h-[36px] ${
                  key === 'backspace'
                    ? 'bg-zinc-700 text-zinc-300 hover:bg-zinc-600'
                    : 'bg-zinc-800 text-zinc-100 hover:bg-zinc-700 border border-zinc-700'
                }`}
              >
                {key === 'backspace' ? '\u232B' : key}
              </button>
            {/each}
          </div>
        </div>{/if}
      <div class="flex gap-2">
        <button
          onclick={() => (calStep = 'idle')}
          class="flex-1 px-4 py-2 rounded-lg text-sm bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[40px]"
        >
          {t('common.cancel', 'Cancel')}
        </button>
        <button
          onclick={handleCalStep}
          disabled={calibrating}
          class="flex-1 px-4 py-2 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 disabled:opacity-40 transition-colors min-h-[40px]"
        >
          {calibrating
            ? '...'
            : calStep === 'tare'
              ? t('spoolbuddy.settings.setZero', 'Set Zero')
              : t('spoolbuddy.settings.calibrateNow', 'Calibrate')}
        </button>
      </div>
    </div>{/if}
</div>
