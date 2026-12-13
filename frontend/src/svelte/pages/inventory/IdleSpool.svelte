<script lang="ts">
  import SpoolIcon from './SpoolIcon.svelte';
  import { styles } from './styles';
  import { onMount } from 'svelte';
  import { t as translations } from '../../i18n';
  import { SPOOL_COLORS } from './SpoolBuddyDashboardTypes';

  const t = $derived($translations);
  let colorIndex = $state.raw(0);
  onMount(() => {
    const interval = setInterval(() => {
      colorIndex = (colorIndex + 1) % SPOOL_COLORS.length;
    }, 5000);
    return () => clearInterval(interval);
  });
  const currentColor = $derived(SPOOL_COLORS[colorIndex]);
</script>

<div class="flex flex-col items-center text-center">
  <div class="relative mb-6 flex items-center justify-center" use:styles={{ width: 160, height: 160 }}>
    <div class="absolute inset-0 flex items-center justify-center pointer-events-none">
      {#each [0, 1] as i (i)}
        <div
          class="absolute rounded-full border spoolbuddy-optimized-ping"
          use:styles={{
            width: 80,
            height: 80,
            borderColor: `${currentColor}4D`,
            transition: 'border-color 140ms linear',
            animationDelay: `${i * 0.8}s`,
          }}
        ></div>
      {/each}
    </div>

    <div class="relative overflow-hidden rounded-full">
      <div
        class="absolute inset-0 rounded-full opacity-30 spoolbuddy-spool-glow"
        use:styles={{
          background: `radial-gradient(circle, ${currentColor} 0%, transparent 70%)`,
        }}
      ></div>
      <div class="relative" use:styles={{ transition: 'opacity 140ms linear' }}>
        <SpoolIcon color={currentColor} isEmpty={false} size={100} />
      </div>
    </div>
  </div>

  <div class="space-y-2">
    <p class="text-xl font-medium text-zinc-300">
      {t('spoolbuddy.dashboard.readyToScan', 'Ready to scan')}
    </p>
    <p class="text-sm text-zinc-500">
      {t('spoolbuddy.dashboard.idleMessage', 'Place a spool on the scale to identify it')}
    </p>
  </div>

  <div class="mt-6 flex items-center gap-2 text-sm text-zinc-600">
    <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
      <path
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-width="2"
        d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
      />
    </svg>
    <span>{t('spoolbuddy.dashboard.nfcHint', 'NFC tag will be read automatically')}</span>
  </div>
</div>
