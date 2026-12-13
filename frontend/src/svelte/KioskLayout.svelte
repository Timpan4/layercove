<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { WifiOff, House, Layers, Wifi, Box, Settings } from '@lucide/svelte';
  import { api, spoolbuddyApi } from '../api/client';
  import { queryKeys } from '../api/queryKeys';
  import { formatTimeOnly } from '../utils/date';
  import i18n from '../i18n';
  import { t } from './i18n';
  import { theme } from './theme.svelte';
  import { url, navigate } from './router';
  import { connectKiosk, kiosk } from './pages/inventory/kiosk.svelte';
  import { createQuery, createQueries } from './pages/fleet/queries.svelte';
  import KioskKeyboard from './KioskKeyboard.svelte';
  import QuickMenu from './QuickMenu.svelte';

  let { children }: { children: Snippet } = $props();
  const links = [
    { href: '/spoolbuddy', icon: House, label: 'dashboard' },
    { href: '/spoolbuddy/ams', icon: Layers, label: 'ams' },
    { href: '/spoolbuddy/write-tag', icon: Wifi, label: 'writeTag' },
    { href: '/spoolbuddy/inventory', icon: Box, label: 'inventory' },
    { href: '/spoolbuddy/settings', icon: Settings, label: 'settings' },
  ];
  let now = $state(new Date());
  let menu = $state(false);
  let keyboard = $state(false);
  let initialized = false;
  let previousTag = false;
  let touch: Touch | undefined;
  const devices = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: spoolbuddyApi.getDevices,
    refetchInterval: 30000,
  }));
  const device = $derived(kiosk.sbState.deviceId
    ? devices.data?.find((row) => row.device_id === kiosk.sbState.deviceId)
    : devices.data?.[0]);
  const online = $derived(kiosk.sbState.deviceOnline || !!device?.online);
  const updates = createQuery(() => ({
    queryKey: ['spoolbuddy-update-check', device?.device_id],
    queryFn: () => (device ? spoolbuddyApi.checkDaemonUpdate(device.device_id) : Promise.resolve(null)),
    enabled: !!device,
    refetchInterval: 300000,
  }));
  const alert = $derived(
    kiosk.alert ??
      (!online
        ? { type: 'warning', message: 'SpoolBuddy device disconnected' }
        : updates.data?.update_available && updates.data.latest_version
          ? { type: 'info', message: 'Update available: v' + updates.data.latest_version }
          : null),
  );
  const printers = createQuery(() => ({ queryKey: ['printers'], queryFn: () => api.getPrinters() }));
  const statuses = createQueries(() =>
    (printers.data ?? []).map((printer) => ({
      queryKey: queryKeys.printerStatus(printer.id),
      queryFn: () => api.getPrinterStatus(printer.id),
      refetchInterval: 10000,
    })),
  );
  const connected = $derived((printers.data ?? []).filter((_, i) => statuses.current[i]?.data?.connected));
  const tag = $derived(
    !!(kiosk.sbState.matchedSpool || kiosk.sbState.unknownTagUid || kiosk.sbState.unknownTrayUuid),
  );

  onMount(connectKiosk);
  onMount(() => {
    theme.kiosk = true;
    const timer = setInterval(() => (now = new Date()), 1000);
    return () => {
      theme.kiosk = false;
      clearInterval(timer);
      kiosk.selectedPrinterId = null;
      kiosk.alert = null;
      kiosk.displayBrightness = 100;
      kiosk.sbState = {
        weight: null,
        weightStable: false,
        weightDeviceId: null,
        rawAdc: null,
        matchedSpool: null,
        unknownTagUid: null,
        unknownTrayUuid: null,
        deviceOnline: false,
        deviceId: null,
      };
    };
  });

  $effect(() => {
    if (device && !initialized) {
      initialized = true;
      kiosk.displayBrightness = device.display_brightness;
    }
  });
  $effect(() => {
    const language = theme.settings?.language;
    if (language && language !== i18n.language) void i18n.changeLanguage(language);
  });
  $effect(() => {
    if (tag && !previousTag && $url.pathname !== '/spoolbuddy') navigate('/spoolbuddy');
    previousTag = tag;
  });
  $effect(() => {
    if (connected.length && !connected.some((p) => p.id === kiosk.selectedPrinterId))
      kiosk.selectedPrinterId = connected[0].id;
  });

  function swipe(event: TouchEvent) {
    if (!touch) return;
    const dx = event.changedTouches[0].clientX - touch.clientX;
    const dy = event.changedTouches[0].clientY - touch.clientY;
    const start = touch.clientY;
    touch = undefined;
    if (dy >= 50 && Math.abs(dx) < dy && start < 120) {
      menu = true;
    } else if (connected.length >= 2 && Math.abs(dx) >= 50 && Math.abs(dy) <= Math.abs(dx)) {
      const current = connected.findIndex((p) => p.id === kiosk.selectedPrinterId);
      kiosk.selectedPrinterId =
        connected[(current + (dx < 0 ? 1 : -1) + connected.length) % connected.length].id;
    }
  }
</script>

<div
  data-spoolbuddy-kiosk
  role="presentation"
  class="w-screen h-screen bg-bambu-dark text-white flex flex-col overflow-hidden overscroll-x-none touch-pan-y"
  style:filter={kiosk.displayBrightness < 100
    ? 'brightness(' + kiosk.displayBrightness / 100 + ')'
    : undefined}
  ontouchstart={(event) => (touch = event.touches[0])}
  ontouchend={swipe}
>
  <button
    onclick={() => (menu = true)}
    class="w-full h-1.5 bg-bambu-dark-secondary flex justify-center items-center shrink-0 touch-none"
    aria-label="Open quick menu"
  >
    <span class="w-8 h-0.5 rounded-full bg-zinc-600"></span>
  </button>
  <div
    class="h-12 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary flex items-center px-3 gap-4 shrink-0"
  >
    <img
      src="/img/spoolbuddy_logo_dark_small.png"
      alt="SpoolBuddy"
      width="113"
      height="28"
      class="h-7 w-auto shrink-0"
    />
    <div class="flex-1 flex justify-center min-w-0">
      <select
        aria-label={$t('nav.printers')}
        bind:value={kiosk.selectedPrinterId}
        class="bg-bambu-dark text-white text-base px-4 py-2 rounded border border-bambu-dark-tertiary focus:outline-none focus:border-bambu-green min-w-0 sm:min-w-[180px]"
      >
        {#if connected.length === 0}<option value={null}>
            {$t('spoolbuddy.status.noPrinters', 'No printers online')}
          </option>{/if}
        {#each connected as printer (printer.id)}<option value={printer.id}>{printer.name}</option>{/each}
      </select>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      {#if online}
        <div class="flex items-end gap-0.5 h-4">
          {#each [1, 2, 3, 4] as level}<span class="w-1 rounded-sm bg-white" style:height={level * 4 + 'px'}
            ></span>{/each}
        </div>
      {:else}<WifiOff class="w-5 h-5 text-red-400" />{/if}
      <div class="flex items-center gap-1.5">
        <span
          class={[
            'w-3 h-3 rounded-full',
            online ? 'bg-bambu-green shadow-[0_0_6px_rgba(34,197,94,0.5)]' : 'bg-bambu-gray',
          ]}
        ></span>
        <span class="text-sm text-white/50">
          {online ? $t('spoolbuddy.status.backend', 'Backend') : $t('spoolbuddy.status.offline', 'Offline')}
        </span>
      </div>
      <span class="text-white/50 text-base font-mono min-w-[50px] text-right">
        {formatTimeOnly(now, theme.settings?.time_format || 'system')}
      </span>
    </div>
  </div>
  <main class="flex-1 overflow-y-auto">{@render children()}</main>
  {#if !keyboard}
    <div
      class={[
        'h-9 bg-bambu-dark-secondary border-t-2 flex items-center px-3 gap-3 shrink-0',
        alert?.type === 'error'
          ? 'border-red-500'
          : alert?.type === 'warning'
            ? 'border-amber-500'
            : 'border-bambu-dark-tertiary',
      ]}
    >
      <span
        class={[
          'w-3.5 h-3.5 rounded-full',
          alert?.type === 'error'
            ? 'bg-red-500'
            : alert?.type === 'warning'
              ? 'bg-amber-500'
              : 'bg-bambu-green',
        ]}
      ></span>
      <span role="status" class={['flex-1 text-sm truncate', alert ? 'text-white/50' : 'text-bambu-green']}>
        {alert?.message ?? $t('spoolbuddy.status.systemReady', 'System Ready')}
      </span>
    </div>
    <nav class="h-14 bg-bambu-dark-secondary border-t border-bambu-dark-tertiary flex items-stretch shrink-0">
      {#each links as link (link.href)}
        {@const current = $url.pathname === link.href}
        <a
          href={link.href}
          aria-current={current ? 'page' : undefined}
          class={[
            'flex-1 flex flex-col items-center justify-center gap-1 transition-colors',
            current
              ? 'text-bambu-green bg-bambu-dark'
              : 'text-white/50 hover:text-white/70 hover:bg-bambu-dark-tertiary',
          ]}
        >
          <link.icon class="w-6 h-6" /><span class="text-xs font-medium">
            {$t('spoolbuddy.nav.' + link.label)}
          </span>
        </a>
      {/each}
    </nav>
  {/if}
  <KioskKeyboard bind:visible={keyboard} />
</div>
{#if menu}<QuickMenu close={() => (menu = false)} deviceId={device?.device_id} {online} />{/if}
