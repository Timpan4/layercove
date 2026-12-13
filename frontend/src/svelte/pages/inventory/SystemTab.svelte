<script lang="ts">
  import { type SpoolBuddyDevice } from '../../../api/client';
  import UsageBar from './UsageBar.svelte';
  import { t as translations } from '../../i18n';
  import { formatSystemUptime } from './SpoolBuddySettingsPageTypes';

  let { device }: { device: SpoolBuddyDevice } = $props();
  const t = $derived($translations);
  const stats = $derived(device.system_stats);
  const mem = $derived(stats?.memory);
  const disk = $derived(stats?.disk);
  const tempColor = $derived(
    (stats?.cpu_temp_c ?? 0) >= 80
      ? 'text-red-400'
      : (stats?.cpu_temp_c ?? 0) >= 65
        ? 'text-amber-400'
        : 'text-green-400',
  );
  const memColor = $derived(
    (mem?.percent ?? 0) >= 90 ? 'bg-red-500' : (mem?.percent ?? 0) >= 70 ? 'bg-amber-500' : 'bg-green-500',
  );
  const diskColor = $derived(
    (disk?.percent ?? 0) >= 90 ? 'bg-red-500' : (disk?.percent ?? 0) >= 70 ? 'bg-amber-500' : 'bg-green-500',
  );
</script>

{#if !stats}<div class="flex items-center justify-center h-32">
    <p class="text-sm text-zinc-500">
      {t('spoolbuddy.settings.systemStatsWaiting', 'Waiting for system stats...')}
    </p>
  </div>{:else}<div class="space-y-2">
    <div class="grid grid-cols-2 gap-2">
      <div class="bg-zinc-800 rounded-lg p-3">
        <h3 class="text-sm font-semibold text-zinc-300 mb-2">CPU</h3>
        <div class="space-y-1.5 text-xs">
          <div class="flex justify-between">
            <span class="text-zinc-500">{t('spoolbuddy.settings.cores', 'Cores')}</span>
            <span class="text-zinc-300 font-mono">{stats.cpu_count ?? '-'}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-zinc-500">{t('spoolbuddy.settings.loadAvg', 'Load Avg')}</span>
            <span class="text-zinc-300 font-mono">
              {stats.load_avg ? stats.load_avg.join(' / ') : '-'}
            </span>
          </div>
          <div class="flex justify-between">
            <span class="text-zinc-500">{t('spoolbuddy.settings.temp', 'Temp')}</span>
            <span class={`font-mono font-medium ${tempColor}`}>
              {stats?.cpu_temp_c != null ? `${stats?.cpu_temp_c}\u00B0C` : '-'}
            </span>
          </div>
        </div>
      </div>

      <div class="bg-zinc-800 rounded-lg p-3">
        <h3 class="text-sm font-semibold text-zinc-300 mb-2">
          {t('spoolbuddy.settings.memory', 'Memory')}
        </h3>
        {#if mem}<div class="space-y-1.5">
            <UsageBar percent={mem.percent ?? 0} color={memColor} />
            <div class="space-y-1 text-xs">
              <div class="flex justify-between">
                <span class="text-zinc-500">{t('spoolbuddy.settings.used', 'Used')}</span>
                <span class="text-zinc-300 font-mono">{mem.used_mb} / {mem.total_mb} MB</span>
              </div>
              <div class="flex justify-between">
                <span class="text-zinc-500">{t('spoolbuddy.settings.available', 'Free')}</span>
                <span class="text-zinc-300 font-mono">{mem.available_mb} MB</span>
              </div>
            </div>
          </div>{:else}<span class="text-xs text-zinc-500">-</span>{/if}
      </div>
    </div>

    <div class="bg-zinc-800 rounded-lg px-3 py-2">
      <div class="flex items-center gap-3">
        <h3 class="text-sm font-semibold text-zinc-300 shrink-0">
          {t('spoolbuddy.settings.disk', 'Disk')}
        </h3>
        {#if disk}
          <div class="flex-1"><UsageBar percent={disk.percent ?? 0} color={diskColor} /></div>
          <span class="text-xs text-zinc-300 font-mono shrink-0">{disk.used_gb} / {disk.total_gb} GB</span>
        {:else}<span class="text-xs text-zinc-500">-</span>{/if}
      </div>
    </div>

    <div class="grid grid-cols-2 gap-2">
      <div class="bg-zinc-800 rounded-lg p-3">
        <h3 class="text-sm font-semibold text-zinc-300 mb-1.5">
          {t('spoolbuddy.settings.osInfo', 'OS')}
        </h3>
        <div class="space-y-1 text-xs">
          {#if stats.os?.os}<div class="flex justify-between">
              <span class="text-zinc-500">{t('spoolbuddy.settings.distro', 'Distro')}</span>
              <span class="text-zinc-300 truncate ml-2">{stats.os.os}</span>
            </div>{/if}
          {#if stats.os?.kernel}<div class="flex justify-between">
              <span class="text-zinc-500">{t('spoolbuddy.settings.kernel', 'Kernel')}</span>
              <span class="text-zinc-300 font-mono truncate ml-2">{stats.os.kernel}</span>
            </div>{/if}
          {#if stats.os?.arch}<div class="flex justify-between">
              <span class="text-zinc-500">{t('spoolbuddy.settings.arch', 'Arch')}</span>
              <span class="text-zinc-300 font-mono">{stats.os.arch}</span>
            </div>{/if}
        </div>
      </div>
      <div class="bg-zinc-800 rounded-lg p-3">
        <h3 class="text-sm font-semibold text-zinc-300 mb-1.5">
          {t('spoolbuddy.settings.runtime', 'Runtime')}
        </h3>
        <div class="space-y-1 text-xs">
          {#if stats.os?.python}<div class="flex justify-between">
              <span class="text-zinc-500">Python</span>
              <span class="text-zinc-300 font-mono">{stats.os.python}</span>
            </div>{/if}
          {#if stats.system_uptime_s != null}<div class="flex justify-between">
              <span class="text-zinc-500">{t('spoolbuddy.settings.systemUptime', 'Uptime')}</span>
              <span class="text-zinc-300">{formatSystemUptime(stats.system_uptime_s)}</span>
            </div>{/if}
        </div>
      </div>
    </div>
  </div>{/if}
