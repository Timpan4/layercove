<script lang="ts">
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import DiagnosticModal from './DiagnosticModal.svelte';
  import { FileText, Wand2, Zap } from '@lucide/svelte';
  import { t as translations } from '../../i18n';
  import { formatUptime } from './SpoolBuddySettingsPageTypes';

  let { device }: { device: SpoolBuddyDevice } = $props();
  const t = $derived($translations);
  let diagnosticOpen = $state.raw<'nfc' | 'scale' | 'read_tag' | null>(null);
  let backendUrl = $state.raw('');
  let apiToken = $state.raw('');
  let systemBusy = $state.raw(false);
  let systemMsg = $state.raw<{ type: 'ok' | 'error'; text: string } | null>(null);
  $effect(() => {
    if (!backendUrl && device.backend_url) {
      backendUrl = device.backend_url;
    }
  });
  const saveConfig = async () => {
    if (!backendUrl.trim()) {
      systemMsg = {
        type: 'error',
        text: t('spoolbuddy.settings.systemFieldsRequired', 'Backend URL is required.'),
      };
      return;
    }

    systemBusy = true;
    systemMsg = null;
    try {
      await spoolbuddyApi.updateSystemConfig(
        device.device_id,
        backendUrl.trim(),
        apiToken.trim() || undefined,
      );
      apiToken = '';
      systemMsg = { type: 'ok', text: t('spoolbuddy.settings.systemQueued', 'Config queued.') };
    } catch (e) {
      systemMsg = { type: 'error', text: e instanceof Error ? e.message : t('common.error', 'Error') };
    } finally {
      systemBusy = false;
    }
  };
</script>

<div class="space-y-2">
  <div class="grid grid-cols-2 gap-2">
    <div class="bg-zinc-800 rounded-lg p-3">
      <h3 class="text-sm font-semibold text-zinc-300 mb-2">
        {t('spoolbuddy.settings.nfcReader', 'NFC Reader')}
      </h3>
      <div class="space-y-1.5 text-xs">
        <div class="flex justify-between">
          <span class="text-zinc-500">{t('spoolbuddy.settings.type', 'Type')}</span>
          <span class="text-zinc-300 font-mono">
            {device.nfc_reader_type || 'N/A'}
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-zinc-500">{t('spoolbuddy.settings.connection', 'Connection')}</span>
          <span class="text-zinc-300 font-mono">
            {device.nfc_connection || 'N/A'}
          </span>
        </div>
        <div class="flex justify-between items-center">
          <span class="text-zinc-500">{t('spoolbuddy.status.status', 'Status')}</span>
          <div class="flex items-center gap-1.5">
            <div
              class={`w-2 h-2 rounded-full ${
                device.nfc_ok ? 'bg-green-500' : device.nfc_reader_type ? 'bg-red-500' : 'bg-zinc-600'
              }`}
            ></div>
            <span
              class={device.nfc_ok
                ? 'text-green-400'
                : device.nfc_reader_type
                  ? 'text-red-400'
                  : 'text-zinc-500'}
            >
              {device.nfc_ok
                ? t('spoolbuddy.status.nfcReady', 'Ready')
                : device.nfc_reader_type
                  ? t('common.error', 'Error')
                  : t('spoolbuddy.settings.notConnected', 'N/A')}
            </span>
          </div>
        </div>
      </div>
    </div>

    <div class="bg-zinc-800 rounded-lg p-3">
      <h3 class="text-sm font-semibold text-zinc-300 mb-2">
        {t('spoolbuddy.settings.deviceInfo', 'Device Info')}
      </h3>
      <div class="space-y-1.5 text-xs">
        <div class="flex justify-between">
          <span class="text-zinc-500">{t('spoolbuddy.settings.hostname', 'Host')}</span>
          <span class="text-zinc-300 truncate ml-2">{device.hostname}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-zinc-500">IP</span>
          <span class="text-zinc-300">{device.ip_address}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-zinc-500">{t('spoolbuddy.settings.uptime', 'Uptime')}</span>
          <span class="text-zinc-300">{formatUptime(device.uptime_s)}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-zinc-500">ID</span>
          <span class="text-zinc-400 font-mono truncate ml-2">{device.device_id}</span>
        </div>
      </div>
    </div>
  </div>

  <div class="grid grid-cols-2 gap-2">
    <div class="bg-zinc-800 rounded-lg p-3 space-y-2">
      <h3 class="text-sm font-semibold text-zinc-300">
        {t('spoolbuddy.settings.systemConfig', 'Backend & Auth')}
      </h3>
      <input
        disabled={systemBusy}
        value={backendUrl}
        oninput={(e) => (backendUrl = e.currentTarget.value)}
        placeholder="http://192.168.1.100:5000"
        class="w-full px-2 py-1.5 rounded bg-zinc-900 border border-zinc-700 text-zinc-100 text-xs"
      />
      <div class="flex gap-2">
        <input
          disabled={systemBusy}
          type="password"
          value={apiToken}
          oninput={(e) => (apiToken = e.currentTarget.value)}
          placeholder={t('spoolbuddy.settings.apiTokenPlaceholder', 'API token')}
          class="flex-1 px-2 py-1.5 rounded bg-zinc-900 border border-zinc-700 text-zinc-100 text-xs"
        />
        <button
          onclick={saveConfig}
          disabled={systemBusy}
          class="px-3 py-1.5 rounded bg-green-700 hover:bg-green-600 disabled:bg-zinc-700 text-xs font-medium text-zinc-100"
        >
          {t('spoolbuddy.settings.saveConfig', 'Save')}
        </button>
      </div>
      {#if systemMsg}<div class={`text-xs ${systemMsg.type === 'ok' ? 'text-green-400' : 'text-red-400'}`}>
          {systemMsg.text}
        </div>{/if}
    </div>

    <div class="bg-zinc-800 rounded-lg p-3 flex flex-col gap-2">
      <button
        onclick={() => (diagnosticOpen = 'nfc')}
        class="flex-1 bg-blue-700 hover:bg-blue-600 transition-colors rounded-lg p-2 flex items-center gap-2"
      >
        <Wand2 class="w-4 h-4 text-blue-300 shrink-0" />
        <span class="text-xs font-medium text-blue-100">
          {t('spoolbuddy.settings.nfcDiagnostic', 'NFC Diagnostic')}
        </span>
      </button>
      <button
        onclick={() => (diagnosticOpen = 'scale')}
        class="flex-1 bg-yellow-700 hover:bg-yellow-600 transition-colors rounded-lg p-2 flex items-center gap-2"
      >
        <Zap class="w-4 h-4 text-yellow-300 shrink-0" />
        <span class="text-xs font-medium text-yellow-100">
          {t('spoolbuddy.settings.scaleDiagnostic', 'Scale Diagnostic')}
        </span>
      </button>
      <button
        onclick={() => (diagnosticOpen = 'read_tag')}
        class="flex-1 bg-emerald-700 hover:bg-emerald-600 transition-colors rounded-lg p-2 flex items-center gap-2"
      >
        <FileText class="w-4 h-4 text-emerald-300 shrink-0" />
        <span class="text-xs font-medium text-emerald-100">
          {t('spoolbuddy.settings.readTagDiagnostic', 'Read Tag')}
        </span>
      </button>
    </div>
  </div>

  {#if diagnosticOpen && device}<DiagnosticModal
      type={diagnosticOpen}
      deviceId={device.device_id}
      onClose={() => (diagnosticOpen = null)}
    />{/if}
</div>
