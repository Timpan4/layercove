<script lang="ts">
  import {
    Loader2,
    Trash2,
    Activity,
    Cpu,
    HardDrive,
    Thermometer,
    Wifi,
    WifiOff,
    CheckCircle2,
    XCircle,
    Clock,
    Download,
    Monitor,
    RefreshCw,
    RotateCw,
    Power,
  } from '@lucide/svelte';
  import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
  import { formatRelativeTime } from '../../../utils/date';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';

  function formatUptime(seconds: number): string {
    if (!Number.isFinite(seconds)) return '—';
    if (seconds < 60) return `${seconds}s`;
    const m = Math.floor(seconds / 60);
    if (m < 60) return `${m}m`;
    const h = Math.floor(m / 60);
    const remM = m % 60;
    if (h < 24) return remM ? `${h}h ${remM}m` : `${h}h`;
    const d = Math.floor(h / 24);
    const remH = h % 24;
    return remH ? `${d}d ${remH}h` : `${d}d`;
  }

  function formatMB(mb?: number): string {
    if (mb === undefined || mb === null) return '—';
    if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
    return `${Math.round(mb)} MB`;
  }

  interface DeviceCardProps {
    device: SpoolBuddyDevice;
    onUnregister: (device: SpoolBuddyDevice) => void;
    isDeleting: boolean;
  }

  type ActionKey = 'update' | 'restart_browser' | 'restart_daemon' | 'reboot' | 'shutdown';

  let { device, onUnregister, isDeleting }: DeviceCardProps = $props();

  const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
  const stats = $derived(device.system_stats);

  const mem = $derived(stats?.memory);

  const disk = $derived(stats?.disk);

  const online = $derived(device.online);

  let pendingAction = $state.raw<ActionKey | null>(null);

  let busyAction = $state.raw<ActionKey | null>(null);

  const runAction = async (action: ActionKey) => {
    busyAction = action;
    try {
      if (action === 'update') {
        await spoolbuddyApi.triggerUpdate(device.device_id);
      } else {
        await spoolbuddyApi.systemCommand(device.device_id, action);
      }
      showToast($t('settings.spoolbuddy.commandQueued'), 'success');
    } catch (err) {
      const msg = err instanceof Error ? err.message : $t('settings.spoolbuddy.commandError');
      showToast(msg, 'error');
    } finally {
      busyAction = null;
      pendingAction = null;
    }
  };

  const actions: { key: ActionKey; label: string; icon: typeof Download; variant?: 'danger' }[] = $derived([
    { key: 'update', label: $t('settings.spoolbuddy.update'), icon: Download },
    { key: 'restart_browser', label: $t('settings.spoolbuddy.restartBrowser'), icon: Monitor },
    { key: 'restart_daemon', label: $t('settings.spoolbuddy.restartDaemon'), icon: RefreshCw },
    { key: 'reboot', label: $t('settings.spoolbuddy.reboot'), icon: RotateCw },
    { key: 'shutdown', label: $t('settings.spoolbuddy.shutdown'), icon: Power, variant: 'danger' },
  ]);

  const confirmTitles: Record<ActionKey, string> = $derived({
    update: $t('settings.spoolbuddy.updateConfirmTitle'),
    restart_browser: $t('settings.spoolbuddy.restartBrowserConfirmTitle'),
    restart_daemon: $t('settings.spoolbuddy.restartDaemonConfirmTitle'),
    reboot: $t('settings.spoolbuddy.rebootConfirmTitle'),
    shutdown: $t('settings.spoolbuddy.shutdownConfirmTitle'),
  });

  const confirmBodies: Record<ActionKey, string> = $derived({
    update: $t('settings.spoolbuddy.updateConfirmBody', { hostname: device.hostname }),
    restart_browser: $t('settings.spoolbuddy.restartBrowserConfirmBody', { hostname: device.hostname }),
    restart_daemon: $t('settings.spoolbuddy.restartDaemonConfirmBody', { hostname: device.hostname }),
    reboot: $t('settings.spoolbuddy.rebootConfirmBody', { hostname: device.hostname }),
    shutdown: $t('settings.spoolbuddy.shutdownConfirmBody', { hostname: device.hostname }),
  });
</script>

<Card>
  <CardHeader>
    <div class="flex items-start justify-between gap-3 flex-wrap">
      <div class="min-w-0">
        <div class="flex items-center gap-2">
          <h3 class="text-base font-semibold text-white truncate">{device.hostname}</h3>
          <span
            class={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs font-medium ${
              online
                ? 'bg-green-500/15 text-green-400 border border-green-500/40'
                : 'bg-gray-500/15 text-gray-400 border border-gray-500/40'
            }`}
          >
            {#if online}<Wifi class="w-3 h-3" />{:else}<WifiOff class="w-3 h-3" />{/if}
            {online ? $t('settings.spoolbuddy.online') : $t('settings.spoolbuddy.offline')}
          </span>
        </div>
        <p class="text-xs text-bambu-gray font-mono mt-1 truncate">{device.device_id}</p>
      </div>
      <Button
        variant="danger"
        size="sm"
        onclick={() => onUnregister(device)}
        disabled={isDeleting}
        aria-label={$t('settings.spoolbuddy.unregister')}
      >
        <Trash2 class="w-3.5 h-3.5" />
        <span class="hidden sm:inline">{$t('settings.spoolbuddy.unregister')}</span>
      </Button>
    </div>
  </CardHeader>
  <CardContent className="space-y-3">
    <!-- Connection -->
    <div class="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
      <div>
        <div class="text-bambu-gray">{$t('settings.spoolbuddy.ipAddress')}</div>
        <div class="text-white font-mono">{device.ip_address}</div>
      </div>
      <div>
        <div class="text-bambu-gray">{$t('settings.spoolbuddy.firmware')}</div>
        <div class="text-white">{device.firmware_version ?? '—'}</div>
      </div>
      <div>
        <div class="text-bambu-gray flex items-center gap-1">
          <Clock class="w-3 h-3" />
          {$t('settings.spoolbuddy.lastSeen')}
        </div>
        <div class="text-white">
          {device.last_seen ? formatRelativeTime(device.last_seen) : $t('settings.spoolbuddy.never')}
        </div>
      </div>
      <div>
        <div class="text-bambu-gray">{$t('settings.spoolbuddy.daemonUptime')}</div>
        <div class="text-white">{formatUptime(device.uptime_s)}</div>
      </div>
    </div>

    <!-- Action buttons -->
    <div class="flex flex-wrap gap-2">
      {#each actions as { key, label, icon: Icon, variant } (key)}
        <Button
          variant={variant ?? 'secondary'}
          size="sm"
          onclick={() => (pendingAction = key)}
          disabled={!online || busyAction !== null}
          aria-label={label}
        >
          {#if busyAction === key}<Loader2 class="w-3.5 h-3.5 animate-spin" />{:else}<Icon
              class="w-3.5 h-3.5"
            />{/if}
          <span>{label}</span>
        </Button>
      {/each}
    </div>

    <!-- Hardware flags -->
    <div class="flex items-center gap-3 text-xs flex-wrap">
      <span class="flex items-center gap-1 text-bambu-gray">
        {#if device.nfc_ok}<CheckCircle2 class="w-3.5 h-3.5 text-green-400" />{:else}<XCircle
            class="w-3.5 h-3.5 text-red-400"
          />{/if}
        {$t('settings.spoolbuddy.nfc')}
        {#if device.nfc_reader_type}<span class="text-bambu-gray/70">({device.nfc_reader_type})</span>{/if}
      </span>
      <span class="flex items-center gap-1 text-bambu-gray">
        {#if device.scale_ok}<CheckCircle2 class="w-3.5 h-3.5 text-green-400" />{:else}<XCircle
            class="w-3.5 h-3.5 text-red-400"
          />{/if}
        {$t('settings.spoolbuddy.scale')}
      </span>
    </div>

    <!-- System stats -->
    {#if stats}<div class="pt-2 border-t border-bambu-dark-tertiary">
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 text-xs">
          {#if finite(stats.cpu_temp_c)}<div class="flex items-center gap-2">
              <Thermometer class="w-3.5 h-3.5 text-bambu-gray" />
              <div>
                <div class="text-bambu-gray">{$t('settings.spoolbuddy.cpuTemp')}</div>
                <div class="text-white">{stats.cpu_temp_c.toFixed(1)}°C</div>
              </div>
            </div>{/if}
          {#if Array.isArray(stats.load_avg) && finite(stats.load_avg[0])}<div class="flex items-center gap-2">
              <Activity class="w-3.5 h-3.5 text-bambu-gray" />
              <div>
                <div class="text-bambu-gray">{$t('settings.spoolbuddy.cpuLoad')}</div>
                <div class="text-white">
                  {stats.load_avg[0].toFixed(2)}
                  {finite(stats.cpu_count) && stats.cpu_count > 0
                    ? ` / ${stats.cpu_count} (${Math.round((stats.load_avg[0] / stats.cpu_count) * 100)}%)`
                    : ''}
                </div>
              </div>
            </div>{/if}
          {#if mem && finite(mem.percent) && finite(mem.used_mb) && finite(mem.total_mb)}<div class="flex items-center gap-2">
              <Cpu class="w-3.5 h-3.5 text-bambu-gray" />
              <div>
                <div class="text-bambu-gray">{$t('settings.spoolbuddy.memory')}</div>
                <div class="text-white">
                  {mem.percent.toFixed(0)}% ({formatMB(mem.used_mb)} / {formatMB(mem.total_mb)})
                </div>
              </div>
            </div>{/if}
          {#if disk && finite(disk.percent) && finite(disk.used_gb) && finite(disk.total_gb)}<div class="flex items-center gap-2">
              <HardDrive class="w-3.5 h-3.5 text-bambu-gray" />
              <div>
                <div class="text-bambu-gray">{$t('settings.spoolbuddy.disk')}</div>
                <div class="text-white">
                  {disk.percent.toFixed(0)}% ({disk.used_gb?.toFixed(1)} / {disk.total_gb?.toFixed(1)} GB)
                </div>
              </div>
            </div>{/if}
          {#if finite(stats.system_uptime_s)}<div class="flex items-center gap-2">
              <Clock class="w-3.5 h-3.5 text-bambu-gray" />
              <div>
                <div class="text-bambu-gray">{$t('settings.spoolbuddy.systemUptime')}</div>
                <div class="text-white">{formatUptime(stats.system_uptime_s)}</div>
              </div>
            </div>{/if}
        </div>
        {#if stats.os}<div class="mt-3 text-xs text-bambu-gray font-mono truncate">
            {[stats.os.os, stats.os.kernel, stats.os.arch, stats.os.python && `Python ${stats.os.python}`]
              .filter(Boolean)
              .join(' · ')}
          </div>{/if}
      </div>{/if}
  </CardContent>
  {#if pendingAction}<ConfirmModal
      variant={pendingAction === 'shutdown' || pendingAction === 'reboot' ? 'danger' : 'default'}
      title={confirmTitles[pendingAction]}
      message={confirmBodies[pendingAction]}
      confirmText={$t('settings.spoolbuddy.commandConfirm')}
      isLoading={busyAction !== null}
      onConfirm={() => pendingAction && runAction(pendingAction)}
      onCancel={() => (pendingAction = null)}
    />{/if}
</Card>
