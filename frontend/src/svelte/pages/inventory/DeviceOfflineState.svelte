<script lang="ts">
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  const t = $derived($translations);
</script>

<div class="flex flex-col items-center text-center">
  <div class="relative mb-6 flex items-center justify-center" use:styles={{ width: 160, height: 160 }}>
    <div class="w-24 h-24 rounded-full bg-zinc-800 flex items-center justify-center">
      <svg class="w-12 h-12 text-zinc-600" fill="none" viewBox="0 0 24 24" stroke="currentColor">
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke-width="1.5"
          d="M18.364 5.636a9 9 0 010 12.728m0 0l-12.728-12.728m12.728 12.728L5.636 5.636m12.728 0a9 9 0 00-12.728 0m0 12.728a9 9 0 010-12.728"
        />
      </svg>
    </div>
  </div>
  <div class="space-y-2">
    <p class="text-lg font-medium text-zinc-500">
      {t('spoolbuddy.status.deviceOffline', 'Device Offline')}
    </p>
    <p class="text-sm text-zinc-600">
      {t('spoolbuddy.status.connectDisplay', 'Connect the SpoolBuddy display to scan spools')}
    </p>
  </div>
  <div class="mt-6 flex items-center gap-2 text-xs text-zinc-600">
    <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
      <path
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-width="2"
        d="M8.111 16.404a5.5 5.5 0 017.778 0M12 20h.01m-7.08-7.071c3.904-3.905 10.236-3.905 14.14 0M1.394 9.393c5.857-5.857 15.355-5.857 21.213 0"
      />
    </svg>
    <span>{t('spoolbuddy.status.waitingConnection', 'Waiting for device connection...')}</span>
  </div>
</div>
