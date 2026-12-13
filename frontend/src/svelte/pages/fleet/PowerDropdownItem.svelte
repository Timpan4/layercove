<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import { Power } from '@lucide/svelte';
  import { api, type Printer } from '../../../api/client';
  import { createQuery } from './queries.svelte';

  let {
    printer,
    plug,
    onPowerOn,
    isPowering,
  }: {
    printer: Printer;
    plug: {
      id: number;
      name: string;
    };
    onPowerOn: (plugId: number) => void;
    isPowering: boolean;
  } = $props();
  const offlineStatusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(printer.id),
    queryFn: () => api.getPrinterStatus(printer.id),
    refetchInterval: 30000,
  }));
  const { data: offlineStatus } = $derived(offlineStatusQuery.current);
  const isOffline = $derived(offlineStatusQuery.current.isSuccess && offlineStatus?.connected === false);
  const plugStatusQuery = createQuery(() => ({
    queryKey: ['smartPlugStatus', plug.id],
    queryFn: () => api.getSmartPlugStatus(plug.id),
    refetchInterval: 10000,
  }));
  const { data: plugStatus } = $derived(plugStatusQuery.current);
</script>

{#if !!isOffline}<div
    class="flex items-center justify-between px-3 py-2 hover:bg-gray-100 dark:hover:bg-bambu-dark-tertiary"
  >
    <div class="flex items-center gap-2 min-w-0">
      <span class="text-sm text-white truncate">{printer.name}</span>
      {#if plugStatus}<span
          class={`text-xs px-1.5 py-0.5 rounded ${plugStatus.state === 'ON' ? 'bg-bambu-green/20 text-bambu-green' : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'}`}
        >
          {plugStatus.state || '?'}
        </span>{/if}
    </div>
    <button
      onclick={() => onPowerOn(plug.id)}
      disabled={isPowering || !plugStatusQuery.current.isSuccess || plugStatus?.state !== 'OFF'}
      class={`px-2 py-1 text-xs rounded transition-colors flex items-center gap-1 ${plugStatus?.state === 'ON' ? 'bg-bambu-green/20 text-bambu-green cursor-default' : 'bg-bambu-green/20 text-bambu-green hover:bg-bambu-green hover:text-white'}`}
    >
      <Power class="w-3 h-3" />
      {isPowering ? '...' : 'On'}
    </button>
  </div>{/if}
