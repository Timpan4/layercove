<script lang="ts">
  import { PowerOff, RotateCw, Monitor, ChevronDown, LoaderCircle } from '@lucide/svelte';
  import { api, spoolbuddyApi } from '../api/client';
  import { createQuery, createQueries, queryClient } from './pages/fleet/queries.svelte';
  import { t } from './i18n';
  import Modal from './Modal.svelte';
  import { hasPermission } from './auth.svelte';

  let { close, deviceId, online }: { close: () => void; deviceId?: string; online: boolean } = $props();
  const commands = [
    { id: 'restart_daemon', label: 'restartDaemon', confirm: 'confirmRestartDaemon', icon: RotateCw },
    { id: 'restart_browser', label: 'restartBrowser', confirm: 'confirmRestartBrowser', icon: Monitor },
    { id: 'reboot', label: 'reboot', confirm: 'confirmReboot', icon: RotateCw },
    { id: 'shutdown', label: 'shutdown', confirm: 'confirmShutdown', icon: PowerOff },
  ] as const;
  type Command = (typeof commands)[number];
  type Pending = { command: Command; deviceId?: string } | { id: number; name: string; on: boolean };
  let pending = $state<Pending>();
  let busy = $state(false);
  let error = $state('');
  const printers = createQuery(() => ({ queryKey: ['printers'], queryFn: () => api.getPrinters() }));
  const switches = createQuery(() => ({ queryKey: ['smart-plugs'], queryFn: api.getSmartPlugs }));
  const linked = $derived(
    (printers.data ?? []).flatMap((printer) => {
      const plug = switches.data?.find(
        (p) => p.printer_id === printer.id && p.plug_type !== 'mqtt' && p.enabled,
      );
      return plug ? [{ id: plug.id, name: printer.name }] : [];
    }),
  );
  const statuses = createQueries(() =>
    linked.map((plug) => ({
      queryKey: ['smart-plug-status', plug.id],
      queryFn: () => api.getSmartPlugStatus(plug.id),
      staleTime: 0,
    })),
  );

  async function execute() {
    if (!pending || busy) return;
    const selection = pending;
    busy = true;
    error = '';
    try {
      if ('command' in selection) {
        if (!deviceId || !online || selection.deviceId !== deviceId || !hasPermission('inventory:update')) return;
        await spoolbuddyApi.systemCommand(deviceId, selection.command.id);
        close();
      } else {
        if (!hasPermission('smart_plugs:control')) return;
        await api.controlSmartPlug(selection.id, selection.on ? 'off' : 'on');
        await queryClient.invalidateQueries({ queryKey: ['smart-plug-status', selection.id] });
      }
      pending = undefined;
    } catch (reason) {
      error = reason instanceof Error ? reason.message : $t('common.errorLoading');
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && !pending) close();
  }}
/>
<button class="fixed inset-0 z-40 bg-black/50" aria-label={$t('common.close')} onclick={close}></button>
<div
  class="fixed top-0 left-0 right-0 z-50 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary rounded-b-2xl shadow-2xl animate-slide-down"
>
  <div class="flex justify-center pt-2 pb-1"><div class="w-10 h-1 rounded-full bg-zinc-600"></div></div>
  <div class="px-4 pb-4 max-h-[80vh] overflow-y-auto">
    {#if linked.length}
      <div class="mb-4 space-y-1">
        <h3 class="text-xs font-semibold text-zinc-500 uppercase tracking-wide mb-2">
          {$t('spoolbuddy.quickMenu.printerPower')}
        </h3>
        {#each linked as plug, i (plug.id)}
          {@const status = statuses.current[i]?.data}
          {@const on = status?.state?.toUpperCase() === 'ON'}
          <button
            disabled={busy || !status?.reachable || !['ON','OFF'].includes(status.state?.toUpperCase() ?? '') || !hasPermission('smart_plugs:control')}
            onclick={() => (pending = { ...plug, on })}
            class="w-full flex items-center gap-2 px-3 py-1.5 rounded-lg bg-zinc-800/60 hover:bg-zinc-700/60 transition-colors min-h-[36px]"
          >
            <span class={['w-2 h-2 rounded-full shrink-0', on ? 'bg-green-500' : 'bg-zinc-600']}></span>
            <span class="flex-1 text-sm text-zinc-200 text-left truncate">{plug.name}</span>
            <span class={['text-xs font-medium', on ? 'text-green-400' : 'text-zinc-500']}>
              {status?.state ?? '—'}
            </span>
          </button>
        {/each}
      </div>
    {/if}
    <h3 class="text-xs font-semibold text-zinc-500 uppercase tracking-wide mb-2">
      {$t('spoolbuddy.quickMenu.systemControls')}
    </h3>
    <div class="grid grid-cols-2 gap-2">
      {#each commands as command (command.id)}
        <button
          disabled={!deviceId || !online || busy || !hasPermission('inventory:update')}
          onclick={() => (pending = { command, deviceId })}
          class={[
            'flex items-center gap-2.5 p-3 rounded-xl transition-colors min-h-[48px] disabled:opacity-40',
            command.id === 'reboot'
              ? 'bg-amber-900/30 hover:bg-amber-900/50 text-amber-400'
              : command.id === 'shutdown'
                ? 'bg-red-900/30 hover:bg-red-900/50 text-red-400'
                : 'bg-zinc-800/60 hover:bg-zinc-700/60 text-zinc-300',
          ]}
        >
          <command.icon class="w-4 h-4" /><span class="text-sm font-medium">
            {$t('spoolbuddy.quickMenu.' + command.label)}
          </span>
        </button>
      {/each}
    </div>
    <button onclick={close} class="w-full flex justify-center mt-3 items-center gap-1 text-xs text-zinc-600">
      <ChevronDown class="w-3 h-3" />{$t('spoolbuddy.quickMenu.swipeToClose')}
    </button>
  </div>
</div>
{#if pending}
  <Modal
    label={$t('spoolbuddy.quickMenu.confirmTitle')}
    close={() => {
      pending = undefined;
      error = '';
    }}
  >
    <div class="bg-zinc-800 rounded-2xl p-5 w-full border border-zinc-700">
      <h3 class="text-lg font-semibold text-zinc-100 mb-2">{$t('spoolbuddy.quickMenu.confirmTitle')}</h3>
      <p class="text-sm text-zinc-400 mb-5">
        {'command' in pending
          ? $t('spoolbuddy.quickMenu.' + pending.command.confirm)
          : $t(pending.on ? 'spoolbuddy.quickMenu.confirmPlugOff' : 'spoolbuddy.quickMenu.confirmPlugOn', {
              name: pending.name,
            })}
      </p>
      {#if error}<p class="text-red-400" role="alert">{error}</p>{/if}
      <div class="flex gap-3">
        <button
          class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
          onclick={() => {
            pending = undefined;
            error = '';
          }}
        >
          {$t('common.cancel')}
        </button>
        <button
          disabled={busy}
          onclick={execute}
          class={[
            'flex-1 px-4 py-2.5 rounded-lg text-sm font-medium text-white transition-colors min-h-[44px] disabled:opacity-50',
            'command' in pending
              ? pending.command.id === 'shutdown'
                ? 'bg-red-600'
                : pending.command.id === 'reboot'
                  ? 'bg-amber-600'
                  : 'bg-blue-600'
              : pending.on
                ? 'bg-red-600'
                : 'bg-green-600',
          ]}
        >
          {#if busy}<LoaderCircle class="w-4 h-4 animate-spin mx-auto" />
          {:else}{$t(
              'command' in pending
                ? 'spoolbuddy.quickMenu.confirm'
                : pending.on
                  ? 'spoolbuddy.quickMenu.turnOff'
                  : 'spoolbuddy.quickMenu.turnOn',
            )}{/if}
        </button>
      </div>
    </div>
  </Modal>
{/if}
