<script lang="ts">
  import { activate } from './dom';

  import { X, Play, Square, Trash2, RefreshCw, ArrowDown, ArrowUp, Search } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';

  interface MQTTDebugModalProps {
    printerId: number;
    printerName: string;
    onClose: () => void;
  }
  let { printerId, printerName, onClose }: MQTTDebugModalProps = $props();
  let autoScroll = $state.raw(true);
  let expandedLogs = $state.raw<Set<number>>(new Set());
  let searchQuery = $state.raw('');
  let directionFilter = $state.raw<'all' | 'in' | 'out'>('all');
  const logContainerRef: { current: HTMLDivElement | null } = { current: null };
  const dataQuery = createQuery(() => ({
    queryKey: ['mqtt-logs', printerId],
    queryFn: () => api.getMQTTLogs(printerId),
    refetchInterval: 1000,
  }));
  const { data, isLoading, refetch } = $derived(dataQuery.current);
  const enableMutation = createMutation({
    mutationFn: () => api.enableMQTTLogging(printerId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['mqtt-logs', printerId],
      });
    },
  });
  const disableMutation = createMutation({
    mutationFn: () => api.disableMQTTLogging(printerId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['mqtt-logs', printerId],
      });
    },
  });
  const clearMutation = createMutation({
    mutationFn: () => api.clearMQTTLogs(printerId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['mqtt-logs', printerId],
      });
    },
  });
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  $effect(() => {
    void [data?.logs, autoScroll];
    return untrack(() => {
      if (autoScroll && logContainerRef.current) {
        logContainerRef.current.scrollTop = logContainerRef.current.scrollHeight;
      }
    });
  });
  const toggleExpand = (index: number) => {
    expandedLogs = ((prev: typeof expandedLogs) => {
      const newSet = new Set(prev);
      if (newSet.has(index)) {
        newSet.delete(index);
      } else {
        newSet.add(index);
      }
      return newSet;
    })(expandedLogs);
  };
  const formatTimestamp = (timestamp: string) => {
    const date = new Date(timestamp);
    return date.toLocaleTimeString('en-US', {
      hour12: false,
      fractionalSecondDigits: 3,
    });
  };
  const formatPayload = (payload: unknown, expanded: boolean): string => {
    if (payload === undefined || payload === null) {
      return '<empty>';
    }
    const obj = typeof payload === 'string' ? JSON.parse(payload) : payload;
    const json = JSON.stringify(obj, null, expanded ? 2 : 0);
    if (!expanded && json.length > 100) {
      return json.substring(0, 100) + '...';
    }
    return json;
  };
  const loggingEnabled = $derived(data?.logging_enabled ?? false);
  const logs = $derived.by(() => data?.logs ?? []);
  const filteredLogs = $derived.by(() => {
    return logs.filter((log) => {
      if (directionFilter !== 'all' && log.direction !== directionFilter) {
        return false;
      }
      if (searchQuery.trim()) {
        const query = searchQuery.toLowerCase();
        const topicMatch = log.topic.toLowerCase().includes(query);
        const payloadStr = JSON.stringify(log.payload).toLowerCase();
        const payloadMatch = payloadStr.includes(query);
        return topicMatch || payloadMatch;
      }
      return true;
    });
  });
</script>

<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4">
  <div class="bg-bambu-dark-secondary rounded-lg max-w-4xl w-full max-h-[85vh] flex flex-col">
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
      <div>
        <h2 class="text-lg font-semibold text-white">{$t('mqttDebug.title')}</h2>
        <p class="text-sm text-bambu-gray">{printerName}</p>
      </div>
      <button onclick={onClose} class="text-bambu-gray hover:text-white transition-colors">
        <X class="w-5 h-5" />
      </button>
    </div>

    <div class="flex flex-col gap-2 p-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2">
        {#if loggingEnabled}<Button
            size="sm"
            variant="secondary"
            onclick={() => disableMutation.mutate()}
            disabled={disableMutation.isPending}
          >
            <Square class="w-4 h-4" />
            {$t('mqttDebug.stopLogging')}
          </Button>{:else}<Button
            size="sm"
            onclick={() => enableMutation.mutate()}
            disabled={enableMutation.isPending}
          >
            <Play class="w-4 h-4" />
            {$t('mqttDebug.startLogging')}
          </Button>{/if}
        <Button
          size="sm"
          variant="secondary"
          onclick={() => clearMutation.mutate()}
          disabled={clearMutation.isPending || logs.length === 0}
        >
          <Trash2 class="w-4 h-4" />
          {$t('mqttDebug.clearLog')}
        </Button>
        <Button size="sm" variant="secondary" onclick={() => refetch()} disabled={isLoading}>
          <RefreshCw class={`w-4 h-4 ${isLoading ? 'animate-spin' : ''}`} />
        </Button>
        <div class="flex-1"></div>
        <label class="flex items-center gap-2 text-sm text-bambu-gray cursor-pointer">
          <input
            type="checkbox"
            checked={autoScroll}
            onchange={(e) => (autoScroll = e.currentTarget.checked)}
            class="rounded border-bambu-dark-tertiary"
          />
          Auto-scroll
        </label>
        <span class="text-sm text-bambu-gray">
          {filteredLogs.length}/{logs.length}
        </span>
      </div>

      <div class="flex items-center gap-2">
        <div class="relative flex-1">
          <Search class="absolute left-2.5 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
          <input
            type="text"
            placeholder={$t('mqttDebug.searchPlaceholder')}
            value={searchQuery}
            oninput={(e) => (searchQuery = e.currentTarget.value)}
            class="w-full pl-8 pr-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
          />
          {#if searchQuery}<button
              onclick={() => (searchQuery = '')}
              class="absolute right-2 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
            >
              <X class="w-4 h-4" />
            </button>{/if}
        </div>
        <div class="flex items-center gap-1 bg-bambu-dark rounded border border-bambu-dark-tertiary">
          <button
            onclick={() => (directionFilter = 'all')}
            class={`px-2 py-1.5 text-xs rounded-l transition-colors ${directionFilter === 'all' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white'}`}
          >
            {$t('mqttDebug.all')}
          </button>
          <button
            onclick={() => (directionFilter = 'in')}
            class={`px-2 py-1.5 text-xs transition-colors flex items-center gap-1 ${directionFilter === 'in' ? 'bg-blue-500 text-white' : 'text-bambu-gray hover:text-white'}`}
          >
            <ArrowDown class="w-3 h-3" />
            {$t('mqttDebug.incoming')}
          </button>
          <button
            onclick={() => (directionFilter = 'out')}
            class={`px-2 py-1.5 text-xs rounded-r transition-colors flex items-center gap-1 ${directionFilter === 'out' ? 'bg-green-500 text-white' : 'text-bambu-gray hover:text-white'}`}
          >
            <ArrowUp class="w-3 h-3" />
            {$t('mqttDebug.outgoing')}
          </button>
        </div>
      </div>
    </div>

    <div
      bind:this={logContainerRef.current}
      class="flex-1 overflow-auto p-4 font-mono text-xs bg-black min-h-[400px]"
    >
      {#if logs.length === 0}<div class="flex flex-col items-center justify-center h-full text-bambu-gray">
          <p class="mb-2">{$t('mqttDebug.noMessages')}</p>
          {#if !loggingEnabled}<p class="text-sm">{$t('mqttDebug.startLoggingHint')}</p>{/if}
        </div>{:else}{#if filteredLogs.length === 0}<div
            class="flex flex-col items-center justify-center h-full text-bambu-gray"
          >
            <p class="mb-2">{$t('mqttDebug.noMessagesMatch')}</p>
            <p class="text-sm">{$t('mqttDebug.adjustFilterHint')}</p>
          </div>{:else}<div class="space-y-1">
            {#each filteredLogs as log, index (index)}
              {@const isExpanded = expandedLogs.has(index)}
              {@const isIncoming = log.direction === 'in'}
              <div
                role="button"
                tabindex="0"
                onkeydown={activate}
                class={`p-2 rounded cursor-pointer hover:bg-bambu-dark-secondary transition-colors ${isExpanded ? 'bg-bambu-dark-secondary' : ''}`}
                onclick={() => toggleExpand(index)}
              >
                <div class="flex items-start gap-2">
                  <span class="text-bambu-gray shrink-0">
                    {formatTimestamp(log.timestamp)}
                  </span>
                  <span
                    class={`shrink-0 ${isIncoming ? 'text-blue-400' : 'text-green-400'}`}
                    title={isIncoming ? $t('mqttDebug.incoming') : $t('mqttDebug.outgoing')}
                  >
                    {#if isIncoming}<ArrowDown class="w-3 h-3" />{:else}<ArrowUp class="w-3 h-3" />{/if}
                  </span>
                  <span class="text-purple-400 shrink-0">{log.topic}</span>
                </div>
                {#if isExpanded}<pre
                    class="mt-2 p-3 bg-gray-900 border border-gray-700 rounded text-green-400 overflow-x-auto whitespace-pre-wrap break-all max-h-96 overflow-y-auto text-xs">
                        {formatPayload(log.payload, true)}
                      </pre>{:else}<pre class="mt-1 text-white/80 truncate">
                        {formatPayload(log.payload, false)}
                      </pre>{/if}
              </div>
            {/each}
          </div>{/if}{/if}
    </div>

    <div class="flex items-center justify-between p-4 border-t border-bambu-dark-tertiary">
      <div class="text-sm text-bambu-gray">
        {#if loggingEnabled}<span class="flex items-center gap-2">
            <span class="w-2 h-2 bg-green-500 rounded-full animate-pulse"></span>
            {$t('mqttDebug.loggingActive')}
          </span>{:else}<span>{$t('mqttDebug.loggingStopped')}</span>{/if}
      </div>
      <Button variant="secondary" onclick={onClose}>
        {$t('common.close')}
      </Button>
    </div>
  </div>
</div>
