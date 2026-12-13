<script lang="ts">
  import { createTimer } from './timer';
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import { createQuery } from './query.svelte';
  import { t as translations } from '../../i18n';

  let { device }: { device: SpoolBuddyDevice } = $props();
  const t = $derived($translations);
  const reloadTimer = createTimer();
  let busy = $state.raw<'checking' | 'applying' | null>(null);
  let error = $state.raw<string | null>(null);
  let sshExpanded = $state.raw(false);
  let copied = $state.raw(false);
  const copyTimer = createTimer();
  const isUpdating = $derived(device.update_status === 'pending' || device.update_status === 'updating');
  const acknowledgment = createTimer();
  let requested = $state.raw<{ status: string | null; message: string | null; version: string | null } | null>(null);
  $effect(() => {
    if (!requested) return;
    if (isUpdating || device.update_status !== requested.status ||
        device.update_message !== requested.message || device.firmware_version !== requested.version) {
      acknowledgment.cancel();
      requested = null;
      busy = null;
    }
  });
  // Reload the page when daemon comes back online after an update
  $effect(() => {
    const handleOnline = () => {
      if (isUpdating) {
        // Daemon re-registered — reload to get fresh version + state
        reloadTimer.schedule(() => window.location.reload(), 1000);
      }
    };
    window.addEventListener('spoolbuddy-online', handleOnline);
    return () => window.removeEventListener('spoolbuddy-online', handleOnline);
  });
  const updateResultQuery = createQuery(() => ({
    queryKey: ['spoolbuddy-update-check', device.device_id],
    queryFn: () => spoolbuddyApi.checkDaemonUpdate(device.device_id),
    staleTime: 0,
  }));
  const { data: updateResult, refetch } = $derived(updateResultQuery.current);
  const sshKeyDataQuery = createQuery(() => ({
    queryKey: ['spoolbuddy-ssh-key'],
    queryFn: () => spoolbuddyApi.getSSHPublicKey(),
    enabled: sshExpanded,
    staleTime: Infinity,
  }));
  const { data: sshKeyData } = $derived(sshKeyDataQuery.current);
  const checkForUpdates = async () => {
    busy = 'checking';
    error = null;
    try {
      await refetch();
    } finally {
      busy = null;
    }
  };
  const applyUpdate = async () => {
    busy = 'applying';
    error = null;
    const snapshot = { status: device.update_status, message: device.update_message, version: device.firmware_version };
    try {
      await spoolbuddyApi.triggerUpdate(device.device_id);
      requested = snapshot;
      acknowledgment.schedule(() => {
        requested = null;
        busy = null;
        error = t('spoolbuddy.settings.updateFailed');
      }, 15000);
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to trigger update';
      busy = null;
    }
  };
  const showSpinner = $derived(busy != null || isUpdating);
  const copyKey = async () => {
    if (sshKeyData?.public_key) {
      try {
        await navigator.clipboard.writeText(sshKeyData.public_key);
      } catch (reason) {
        error = reason instanceof Error ? reason.message : t('common.error');
        return;
      }
      copied = true;
      copyTimer.schedule(() => (copied = false), 2000);
    }
  };
  const displayVersion = $derived(
    device.firmware_version ||
      (updateResult?.current_version && updateResult.current_version !== '0.0.0'
        ? updateResult.current_version
        : null),
  );
</script>

<div class="space-y-3">
  <div class="bg-zinc-800 rounded-lg p-3 space-y-3">
    <div class="flex justify-between items-center text-sm">
      <span class="text-zinc-500">{t('spoolbuddy.settings.currentVersion', 'Current Version')}</span>
      <span class="text-zinc-200 font-mono">
        {#if displayVersion}{displayVersion}{:else}<span class="text-zinc-500 italic text-xs"
            >{t('spoolbuddy.settings.versionPending', 'Waiting for daemon...')}</span
          >{/if}
      </span>
    </div>

    {#if showSpinner}<div class="flex items-center gap-2">
        <svg class="w-4 h-4 animate-spin text-green-400 flex-shrink-0" viewBox="0 0 24 24" fill="none">
          <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" />
          <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z" />
        </svg>
        <span class="text-green-300 text-xs">
          {busy === 'checking'
            ? t('spoolbuddy.settings.checking', 'Checking for updates...')
            : device.update_message || t('spoolbuddy.settings.updateWaiting', 'Updating...')}
        </span>
      </div>{:else if device.update_status === 'error'}<p class="text-xs text-red-300">
        {device.update_message || t('spoolbuddy.settings.updateFailed', 'Update failed')}
      </p>{:else if error}<p class="text-xs text-red-300">
        {error}
      </p>{:else if updateResult?.update_available}<p class="text-xs text-green-300">
        {t('spoolbuddy.settings.updateAvailable', 'Update available')}: {displayVersion} → {updateResult.latest_version}
      </p>{/if}

    {#if !showSpinner}{#if updateResult?.update_available}<button
          onclick={applyUpdate}
          disabled={!device.online}
          class="w-full px-3 py-2 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 disabled:opacity-40 transition-colors"
        >
          {!device.online
            ? t('spoolbuddy.settings.deviceOffline', 'Device Offline')
            : t('spoolbuddy.settings.applyUpdate', 'Apply Update')}
        </button>{:else}<div class="flex gap-2">
          <button
            onclick={checkForUpdates}
            class="flex-1 px-3 py-2 rounded-lg text-xs font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors"
          >
            {t('spoolbuddy.settings.checkUpdates', 'Check for Updates')}
          </button>
          <button
            onclick={applyUpdate}
            disabled={!device.online}
            class="px-3 py-2 rounded-lg text-xs font-medium bg-zinc-700 text-zinc-400 hover:bg-zinc-600 hover:text-zinc-200 disabled:opacity-40 transition-colors"
          >
            {t('spoolbuddy.settings.forceUpdate', 'Force Update')}
          </button>
        </div>{/if}{/if}
  </div>

  <div class="bg-zinc-800 rounded-lg p-3">
    <button
      onclick={() => (sshExpanded = !sshExpanded)}
      class="w-full flex justify-between items-center text-xs"
    >
      <span class="font-medium text-zinc-400">
        {t('spoolbuddy.settings.sshSetup', 'SSH Setup')}
      </span>
      <svg
        class={`w-3 h-3 text-zinc-500 transition-transform ${sshExpanded ? 'rotate-180' : ''}`}
        fill="none"
        viewBox="0 0 24 24"
        stroke="currentColor"
        stroke-width={2}
      >
        <path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" />
      </svg>
    </button>
    {#if sshExpanded}<div class="mt-2 space-y-2">
        <p class="text-xs text-zinc-500">
          {t(
            'spoolbuddy.settings.sshDescription',
            'SSH key is deployed automatically. For manual setup, add this key to ~/.ssh/authorized_keys on the device.',
          )}
        </p>
        {#if sshKeyData?.public_key}<div class="relative">
            <pre
              class="bg-zinc-900 rounded p-2 text-[10px] text-zinc-400 font-mono break-all whitespace-pre-wrap">
{sshKeyData.public_key}
</pre>
            <button
              onclick={copyKey}
              class="absolute top-1 right-1 px-1.5 py-0.5 rounded text-[10px] bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors"
            >
              {copied ? t('common.copied', 'Copied!') : t('common.copy', 'Copy')}
            </button>
          </div>{:else}<span class="text-[10px] text-zinc-500 italic">
            {t('spoolbuddy.settings.sshKeyLoading', 'Loading...')}
          </span>{/if}
      </div>{/if}
  </div>
</div>
