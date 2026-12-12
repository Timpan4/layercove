<script lang="ts">
  import { createTimer } from './timer';
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import { onDestroy, untrack } from 'svelte';
  import { t as translations } from '../../i18n';
  import { BLANK_OPTIONS } from './SpoolBuddySettingsPageTypes';

  let {
    device,
    onBrightnessChange,
  }: {
    device: SpoolBuddyDevice;
    onBrightnessChange: (value: number) => void;
  } = $props();
  const t = $derived($translations);
  const savedTimer = createTimer();
  let brightness = $state.raw(untrack(() => device.display_brightness));
  let blankTimeout = $state.raw(untrack(() => device.display_blank_timeout));
  let saved = $state.raw(false);
  const debounce = createTimer();
  let editing = false;
  let revision = 0;
  let writes = Promise.resolve();
  onDestroy(() => { revision++; });
  $effect(() => {
    const { display_brightness, display_blank_timeout } = device;
    if (editing) return;
    brightness = display_brightness;
    blankTimeout = display_blank_timeout;
  });
  const showSaved = () => {
    saved = true;
    savedTimer.schedule(() => (saved = false), 1500);
  };
  const sendDisplayUpdate = (b: number, bt: number) => {
    const id = device.device_id;
    const edit = ++revision;
    editing = true;
    saved = false;
    debounce.schedule(() => {
      writes = writes.then(async () => {
        if (edit !== revision) return;
        try {
          await spoolbuddyApi.updateDisplay(id, b, bt);
          if (edit === revision) showSaved();
        } catch (error) {
          console.error('Failed to update display:', error);
        } finally {
          if (edit === revision) editing = false;
        }
      });
    }, 300);
  };
  const handleBrightnessChange = (value: number) => {
    brightness = value;
    onBrightnessChange(value); // Instant layout update
    sendDisplayUpdate(value, blankTimeout);
  };
  const handleBlankTimeoutChange = (value: number) => {
    blankTimeout = value;
    sendDisplayUpdate(brightness, value);
  };
</script>

<div class="space-y-4">
  <div class="bg-zinc-800 rounded-lg p-4">
    <div class="flex items-center justify-between mb-3">
      <h3 class="text-sm font-semibold text-zinc-300">
        {t('spoolbuddy.settings.brightness', 'Brightness')}
      </h3>
      {#if saved}<span class="text-xs text-green-400 flex items-center gap-1 animate-pulse">
          <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={3}>
            <path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" />
          </svg>
          {t('spoolbuddy.settings.saved', 'Saved')}
        </span>{/if}
    </div>
    <div class="flex items-center gap-3">
      <svg
        class="w-4 h-4 text-zinc-500 flex-shrink-0"
        fill="none"
        viewBox="0 0 24 24"
        stroke="currentColor"
        stroke-width={2}
      >
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          d="M12 3v1m0 16v1m9-9h-1M4 12H3m15.364 6.364l-.707-.707M6.343 6.343l-.707-.707m12.728 0l-.707.707M6.343 17.657l-.707.707M16 12a4 4 0 11-8 0 4 4 0 018 0z"
        />
      </svg>
      <input
        type="range"
        min={0}
        max={100}
        value={brightness}
        oninput={(e) => handleBrightnessChange(parseInt(e.currentTarget.value))}
        class="flex-1 h-2 bg-zinc-700 rounded-lg appearance-none cursor-pointer accent-green-500"
      />
      <span class="text-sm font-mono text-zinc-400 w-10 text-right">{brightness}%</span>
    </div>
    {#if !device.has_backlight}<p class="text-xs text-zinc-600 mt-2">
        {t(
          'spoolbuddy.settings.noBacklight',
          'No DSI backlight detected. Brightness control requires a DSI display.',
        )}
      </p>{/if}
  </div>

  <div class="bg-zinc-800 rounded-lg p-4">
    <h3 class="text-sm font-semibold text-zinc-300 mb-1">
      {t('spoolbuddy.settings.screenBlank', 'Screen Blank Timeout')}
    </h3>
    <p class="text-xs text-zinc-500 mb-3">
      {t('spoolbuddy.settings.screenBlankDesc', 'Screen turns off after inactivity. Touch to wake.')}
    </p>
    <div class="grid grid-cols-3 gap-2">
      {#each BLANK_OPTIONS as opt (opt.value)}
        <button
          onclick={() => handleBlankTimeoutChange(opt.value)}
          class={`px-3 py-2 rounded-lg text-sm font-medium transition-colors min-h-[40px] ${
            blankTimeout === opt.value
              ? 'bg-green-600 text-white'
              : 'bg-zinc-700 text-zinc-300 hover:bg-zinc-600'
          }`}
        >
          {opt.value === 0 ? t('common.off') : opt.label}
        </button>
      {/each}
    </div>
  </div>
  <p class="text-xs text-zinc-600 text-center">
    {t('spoolbuddy.settings.displayNote', 'Brightness is applied as a software filter.')}
  </p>
</div>
