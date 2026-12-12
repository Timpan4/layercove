<script lang="ts">
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import StepIndicator from './StepIndicator.svelte';
  import { createTimer } from './timer';
  import { createTare } from './tare.svelte';
  import { t as translations } from '../../i18n';
  import { formatDateTime } from './SpoolBuddySettingsPageTypes';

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
  let calStep = $state.raw<'idle' | 'tare' | 'weight'>('idle');
  let knownWeight = $state.raw('500');
  let tareRawAdc = $state.raw<number | null>(null);
  let calibrating = $state(false);
  const validSample = $derived(weightStable && Number.isFinite(weight) && Number.isFinite(rawAdc));
  let status = $state.raw<{ type: 'ok' | 'error'; msg: string } | null>(null);
  const dismiss = createTimer();
  const scheduleStatusDismiss = (ms: number) => dismiss.schedule(() => (status = null), ms);
  const tare = createTare(() => device, (zero) => {
    if (zero !== null) {
      tareRawAdc = zero;
      calStep = 'weight';
      status = { type: 'ok', msg: t('spoolbuddy.settings.zeroSet') };
    } else {
      status = { type: 'ok', msg: t('spoolbuddy.settings.tareComplete') };
    }
    scheduleStatusDismiss(3000);
  }, (timeout) => {
    status = { type: 'error', msg: t(timeout ? 'spoolbuddy.settings.tareTimedOut' : 'spoolbuddy.settings.tareFailed') };
    scheduleStatusDismiss(5000);
  });
  const busy = $derived(calibrating || tare.busy);
  const numpadPress = (key: string) => {
    if (key === 'backspace') {
      knownWeight = knownWeight.slice(0, -1) || '';
    } else if (key === '.' && !knownWeight.includes('.')) {
      knownWeight = knownWeight + '.';
    } else if (key >= '0' && key <= '9') {
      knownWeight = knownWeight === '0' ? key : knownWeight + key;
    }
  };
  const handleTare = () => {
    if (busy) return;
    dismiss.cancel();
    status = { type: 'ok', msg: t('spoolbuddy.settings.tareSet') };
    void tare.start(calStep === 'tare' ? rawAdc : null);
  };
  const handleCalStep = async () => {
    if (busy || !validSample) return;
    if (calStep === 'tare') {
      handleTare();
    } else if (calStep === 'weight') {
      const weightNum = parseFloat(knownWeight);
      if (tareRawAdc === null || rawAdc === null || !weightNum || weightNum <= 0) return;
      calibrating = true;
      status = null;
      try {
        await spoolbuddyApi.setCalibrationFactor(
          device.device_id,
          weightNum,
          rawAdc,
          tareRawAdc,
        );
        status = { type: 'ok', msg: t('spoolbuddy.settings.calibrationDone', 'Calibration complete!') };
        scheduleStatusDismiss(3000);
        calStep = 'idle';
      } catch {
        status = { type: 'error', msg: t('spoolbuddy.settings.calibrationFailed', 'Calibration failed') };
        scheduleStatusDismiss(5000);
      } finally {
        calibrating = false;
      }
    }
  };
</script>

{#if calStep === 'idle'}<div class="flex flex-col h-full">
    <div class="bg-zinc-800 rounded-lg p-3 mb-3">
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <div
            class={`w-2 h-2 rounded-full ${weightStable ? 'bg-green-500' : 'bg-amber-500 animate-pulse'}`}
          ></div>
          <span class="text-lg font-mono text-zinc-200">
            {weight !== null ? `${weight.toFixed(1)} g` : '-- g'}
          </span>
        </div>
        <div class="text-xs text-zinc-500 text-right">
          <span>{t('spoolbuddy.settings.tareOffset', 'Tare')}: {device.tare_offset}</span>
          <span class="mx-1.5">&middot;</span>
          <span>{t('spoolbuddy.settings.calFactor', 'Factor')}: {device.calibration_factor.toFixed(2)}</span>
        </div>
      </div>
      {#if device.last_calibrated_at}<div class="text-xs text-zinc-600 mt-1">
          {t('spoolbuddy.settings.lastCalibrated', 'Last calibrated')}: {formatDateTime(
            device.last_calibrated_at,
          )}
        </div>{/if}
    </div>

    {#if status}<div
        class={`rounded-lg px-3 py-2 mb-3 text-sm ${
          status.type === 'ok'
            ? 'bg-green-900/30 text-green-300 border border-green-800'
            : 'bg-red-900/30 text-red-300 border border-red-800'
        }`}
      >
        {status.msg}
      </div>{/if}

    <div class="flex gap-2">
      <button
        onclick={handleTare}
        disabled={busy}
        class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-200 hover:bg-zinc-600 disabled:opacity-40 transition-colors min-h-[44px] flex items-center justify-center gap-2"
      >
        {#if busy}<svg class="w-4 h-4 animate-spin" viewBox="0 0 24 24" fill="none">
            <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" />
            <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z" />
          </svg>{/if}
        {t('spoolbuddy.weight.tare', 'Tare')}
      </button>
      <button
        disabled={busy}
        onclick={() => {
          calStep = 'tare';
          status = null;
        }}
        class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 transition-colors min-h-[44px]"
      >
        {t('spoolbuddy.weight.calibrate', 'Calibrate')}
      </button>
    </div>
  </div>{:else}<div class="flex gap-3">
    <StepIndicator
      step={calStep}
      labels={{
        tare: t('spoolbuddy.weight.tare', 'Tare'),
        weight: t('spoolbuddy.settings.knownWeight', 'Known weight'),
      }}
    />

    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2 bg-zinc-800 rounded-lg px-3 py-1.5 mb-1.5">
        <div
          class={`w-2 h-2 rounded-full shrink-0 ${weightStable ? 'bg-green-500' : 'bg-amber-500 animate-pulse'}`}
        ></div>
        <span class="text-sm font-mono text-zinc-200">
          {weight !== null ? `${weight.toFixed(1)} g` : '-- g'}
        </span>
        <span class={`text-xs ml-auto ${weightStable ? 'text-green-400' : 'text-amber-400'}`}>
          {weightStable
            ? t('spoolbuddy.settings.stable', 'Stable')
            : t('spoolbuddy.settings.settling', 'Settling...')}
        </span>
      </div>

      {#if status}<div
          class={`rounded-lg px-3 py-1.5 mb-1.5 text-xs ${
            status.type === 'ok'
              ? 'bg-green-900/30 text-green-300 border border-green-800'
              : 'bg-red-900/30 text-red-300 border border-red-800'
          }`}
        >
          {status.msg}
        </div>{/if}

      {#if calStep === 'tare'}<p class="text-sm text-zinc-300 mb-3">
          {t('spoolbuddy.settings.calStep1', 'Remove all items from the scale and press Set Zero.')}
        </p>{:else}
        <div class="flex items-center gap-2 mb-1.5">
          <span class="text-xs text-zinc-400 shrink-0"
            >{t('spoolbuddy.settings.knownWeight', 'Known weight')}</span
          >
          <div
            class="flex-1 bg-zinc-900 border border-zinc-600 rounded px-3 py-1 text-right text-lg font-mono text-zinc-100"
          >
            {knownWeight || '0'}<span class="text-zinc-500 ml-1">g</span>
          </div>
        </div>
        <div class="grid grid-cols-4 gap-1 mb-1.5">
          {#each ['7', '8', '9', 'backspace', '4', '5', '6', '.', '1', '2', '3', '0'] as key (key)}
            <button
              onclick={() => numpadPress(key)}
              class={`rounded text-lg font-medium transition-colors h-[48px] active:scale-95 ${
                key === 'backspace'
                  ? 'bg-zinc-700 text-zinc-300 hover:bg-zinc-600'
                  : 'bg-zinc-800 text-zinc-100 hover:bg-zinc-700 border border-zinc-700'
              }`}
            >
              {key === 'backspace' ? '\u232B' : key}
            </button>
          {/each}
        </div>
      {/if}

      <div class="flex gap-2">
        <button
          disabled={busy}
          onclick={() => {
            calStep = 'idle';
            status = null;
          }}
          class="flex-1 px-4 py-2 rounded-lg text-sm bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors h-[40px]"
        >
          {t('common.cancel', 'Cancel')}
        </button>
        <button
          onclick={handleCalStep}
          disabled={busy || !validSample}
          class="flex-1 px-4 py-2 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 disabled:opacity-40 transition-colors h-[40px] flex items-center justify-center gap-2"
        >
          {#if busy}<svg class="w-4 h-4 animate-spin" viewBox="0 0 24 24" fill="none">
              <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" />
              <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z" />
            </svg>{/if}
          {calStep === 'tare'
            ? t('spoolbuddy.settings.setZero', 'Set Zero')
            : t('spoolbuddy.settings.calibrateNow', 'Calibrate')}
        </button>
      </div>
    </div>
  </div>{/if}
