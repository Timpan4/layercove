<script lang="ts">
  import { Plug, Power, PowerOff, Radio, Zap, LoaderCircle, Wifi, WifiOff } from '@lucide/svelte';
  import { api, type SmartPlug } from '../api/client';
  import { createQueries, queryClient } from './pages/fleet/queries.svelte';
  import { t } from './i18n';
  import { hasPermission } from './auth.svelte';
  import { showToast } from './toast.svelte';
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';

  let { plugs }: { plugs: SmartPlug[] } = $props();
  let open = $state(false);
  let container: HTMLDivElement;
  let confirmation = $state<{ plug: SmartPlug; action: 'on' | 'off' }>();
  let saving = $state(false);
  const statuses = createQueries(() =>
    open
      ? plugs.map((plug) => ({
          queryKey: ['smart-plug-status', plug.id],
          queryFn: () => api.getSmartPlugStatus(plug.id),
          refetchInterval: 10000,
        }))
      : [],
  );

  async function apply() {
    if (!confirmation || saving) return;
    saving = true;
    const { plug, action } = confirmation;
    try {
      await api.controlSmartPlug(plug.id, action);
      await queryClient.invalidateQueries({ queryKey: ['smart-plug-status', plug.id] });
      confirmation = undefined;
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.errorLoading'), 'error');
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!confirmation && event.target instanceof Node && !container.contains(event.target)) open = false;
  }}
  onkeydown={(event) => {
    if (!confirmation && event.key === 'Escape') open = false;
  }}
/>

<div
  bind:this={container}
  class="relative"
  role="presentation"
  onmouseleave={() => {
    if (!confirmation) open = false;
  }}
>
  <button
    onmouseenter={() => (open = true)}
    onclick={() => (open = true)}
    aria-expanded={open}
    class={[
      'p-2 rounded-lg hover:bg-bambu-dark-tertiary transition-colors',
      open ? 'text-bambu-green' : 'text-bambu-gray-light hover:text-white',
    ]}
    title={$t('nav.smartSwitches', 'Smart Switches')}
  >
    <Plug class="w-5 h-5" />
  </button>
  {#if open}
    <div
      class="fixed z-50 left-2 w-72 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-xl -translate-y-full -mt-8"
    >
      <div class="px-4 py-3 border-b border-bambu-dark-tertiary">
        <h3 class="text-sm font-semibold text-white flex items-center gap-2">
          <Plug class="w-4 h-4 text-bambu-green" />Smart Switches
        </h3>
      </div>
      <div class="p-2 max-h-80 overflow-y-auto space-y-1">
        {#each plugs as plug, i (plug.id)}
          {@const status = statuses.current[i]?.data}
          {@const mqtt = plug.plug_type === 'mqtt'}
          {@const reachable = status?.reachable || (mqtt && status?.energy?.power != null)}
          {@const on = status?.state === 'ON'}
          <div
            class="flex items-center justify-between py-2 px-3 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
          >
            <div class="flex items-center gap-2">
              <div
                class={[
                  'p-1.5 rounded',
                  !reachable
                    ? 'bg-red-500/20 text-red-500'
                    : mqtt
                      ? 'bg-teal-500/20 text-teal-500'
                      : on
                        ? 'bg-bambu-green/20 text-bambu-green'
                        : 'bg-bambu-dark text-bambu-gray',
                ]}
              >
                {#if mqtt}<Radio class="w-4 h-4" />{:else}<Plug class="w-4 h-4" />{/if}
              </div>
              <div>
                <p class="text-sm text-white font-medium">{plug.name}</p>
                <div class="flex items-center gap-1 text-xs">
                  {#if statuses.current[i]?.isLoading}<LoaderCircle class="w-3 h-3 animate-spin" />
                  {:else if !reachable}<WifiOff class="w-3 h-3 text-status-error" /><span
                      class="text-status-error"
                    >
                      {mqtt ? 'Waiting' : 'Offline'}
                    </span>
                  {:else}
                    {#if !mqtt}<Wifi class="w-3 h-3 text-status-ok" />{status?.state ?? 'Unknown'}{/if}
                    {#if status?.energy?.power != null}<Zap class="w-3 h-3 text-yellow-500" />{Math.round(
                        status.energy.power,
                      )}W{/if}
                    {#if mqtt}<span class="text-bambu-gray">Monitor</span>{/if}
                  {/if}
                </div>
              </div>
            </div>
            {#if !mqtt}
              <div class="flex gap-1">
                {#each ['on', 'off'] as action}
                  <button
                    disabled={!reachable || saving || !hasPermission('smart_plugs:control')}
                    class={[
                      'p-1.5 rounded transition-colors disabled:opacity-50',
                      action === 'on' && on
                        ? 'bg-bambu-green text-white'
                        : action === 'off' && !on
                          ? 'bg-bambu-dark-tertiary text-white'
                          : 'bg-bambu-dark text-bambu-gray hover:text-white',
                    ]}
                    title={$t(action === 'on' ? 'spoolbuddy.quickMenu.turnOn' : 'spoolbuddy.quickMenu.turnOff')}
                    onclick={() => (confirmation = { plug, action: action === 'on' ? 'on' : 'off' })}
                  >
                    {#if action === 'on'}<Power class="w-4 h-4" />{:else}<PowerOff class="w-4 h-4" />{/if}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</div>

{#if confirmation}
  {@const action = $t(confirmation.action === 'on' ? 'spoolbuddy.quickMenu.turnOn' : 'spoolbuddy.quickMenu.turnOff')}
  <Modal label={action + ' ' + confirmation.plug.name} close={() => (confirmation = undefined)}>
    <div class="p-6 space-y-4">
      <h2 class="text-lg font-semibold text-white">{action} {confirmation.plug.name}</h2>
      <p>{$t(confirmation.action === 'on' ? 'spoolbuddy.quickMenu.confirmPlugOn' : 'spoolbuddy.quickMenu.confirmPlugOff', { name: confirmation.plug.name })}</p>
      <div class="flex justify-end gap-3">
        <Button variant="secondary" onclick={() => (confirmation = undefined)}>{$t('common.cancel')}</Button>
        <Button disabled={saving} onclick={apply}>{action}</Button>
      </div>
    </div>
  </Modal>
{/if}
