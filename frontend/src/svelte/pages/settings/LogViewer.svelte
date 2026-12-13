<script lang="ts">
  import {
    Play,
    Square,
    Trash2,
    RefreshCw,
    Search,
    X,
    ChevronDown,
    ChevronUp,
    AlertCircle,
    AlertTriangle,
    Info,
    Bug,
  } from '@lucide/svelte';
  import { supportApi } from '../../../api/client';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const LOG_LEVELS = ['DEBUG', 'INFO', 'WARNING', 'ERROR'] as const;

  type LogLevel = (typeof LOG_LEVELS)[number];

  const levelColors: Record<LogLevel, string> = {
    DEBUG: 'text-gray-400',
    INFO: 'text-blue-400',
    WARNING: 'text-yellow-400',
    ERROR: 'text-red-400',
  };

  const levelIcons: Record<LogLevel, typeof Info> = {
    DEBUG: Bug,
    INFO: Info,
    WARNING: AlertTriangle,
    ERROR: AlertCircle,
  };

  let autoScroll = $state(true);

  let expandedLogs = $state.raw<Set<number>>(new Set());

  let searchQuery = $state('');

  let levelFilter = $state.raw<LogLevel | 'ALL'>('ALL');

  let isExpanded = $state(false);

  let isStreaming = $state(false);

  let logContainerRef = $state<HTMLDivElement | null>(null);

  // Fetch logs with polling when streaming is enabled
  const dataRequest = createQuery(() => ({
    queryKey: ['application-logs', levelFilter, searchQuery],
    queryFn: () =>
      supportApi.getLogs({
        limit: 200,
        level: levelFilter === 'ALL' ? undefined : levelFilter,
        search: searchQuery || undefined,
      }),
    refetchInterval: isStreaming ? 2000 : false, // Poll every 2 seconds when streaming
    enabled: isExpanded, // Only fetch when viewer is expanded
  }));
  const { data, isLoading, refetch } = $derived(dataRequest.current);

  // Stop streaming when viewer is collapsed
  $effect(() => {
    if (!isExpanded) {
      isStreaming = false;
    }
  });

  const clearMutation = mutation({
    mutationFn: () => supportApi.clearLogs(),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['application-logs'] });
    },
  });

  // Auto-scroll to bottom when new logs arrive
  $effect(() => {
    if (autoScroll && logContainerRef && data?.entries) {
      logContainerRef.scrollTop = logContainerRef.scrollHeight;
    }
  });

  const toggleExpand = (index: number) => {
    expandedLogs = (() => {
      const newSet = new Set(expandedLogs);
      if (newSet.has(index)) {
        newSet.delete(index);
      } else {
        newSet.add(index);
      }
      return newSet;
    })();
  };

  const formatTimestamp = (timestamp: string) => {
    // Input format: "2024-01-15 10:30:45,123"
    const parts = timestamp.split(' ');
    if (parts.length >= 2) {
      return parts[1]; // Return just the time part
    }
    return timestamp;
  };

  const entries = $derived(data?.entries ?? []);

  // Reverse to show newest at bottom (better for auto-scroll UX)
  const displayEntries = $derived([...entries].reverse());
</script>

{#snippet LevelIcon({ level }: { level: string })}
  {@const Icon = levelIcons[level as LogLevel] || Info}
  <Icon class={`w-3.5 h-3.5 ${levelColors[level as LogLevel] || 'text-gray-400'}`} />
{/snippet}
<div class="bg-bambu-dark rounded-lg overflow-hidden">
  <!-- Header - always visible -->
  <button
    onclick={() => (isExpanded = !isExpanded)}
    class="w-full flex items-center justify-between p-4 hover:bg-bambu-dark-tertiary/50 transition-colors"
  >
    <div class="flex items-center gap-3">
      <div
        class={`p-2 rounded-lg ${
          isStreaming ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark-tertiary text-bambu-gray'
        }`}
      >
        <Bug class="w-5 h-5" />
      </div>
      <div class="text-left">
        <p class="font-medium text-white">Application Logs</p>
        <p class="text-sm text-bambu-gray">
          {isStreaming
            ? `Live streaming - ${data?.filtered_count ?? 0} entries`
            : 'View and filter application logs'}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-2">
      {#if isStreaming}<span
          class="flex items-center gap-1.5 px-2 py-1 bg-bambu-green/20 rounded text-bambu-green text-xs"
        >
          <span class="w-1.5 h-1.5 bg-bambu-green rounded-full animate-pulse"></span>
          Live
        </span>{/if}
      {#if isExpanded}<ChevronUp class="w-5 h-5 text-bambu-gray" />{:else}<ChevronDown
          class="w-5 h-5 text-bambu-gray"
        />{/if}
    </div>
  </button>

  <!-- Expanded content -->
  {#if isExpanded}<div class="border-t border-bambu-dark-tertiary">
      <!-- Controls -->
      <div class="flex flex-col gap-2 p-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center gap-2 flex-wrap">
          <!-- Start/Stop streaming button -->
          {#if isStreaming}<button
              onclick={(e) => {
                e.stopPropagation();
                isStreaming = false;
              }}
              class="flex items-center gap-1.5 px-3 py-1.5 text-sm bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400 hover:bg-red-200 dark:hover:bg-red-500/30 rounded transition-colors"
            >
              <Square class="w-4 h-4" />
              Stop
            </button>{:else}<button
              onclick={(e) => {
                e.stopPropagation();
                isStreaming = true;
                refetch(); // Immediately fetch when starting
              }}
              class="flex items-center gap-1.5 px-3 py-1.5 text-sm bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30 rounded transition-colors"
            >
              <Play class="w-4 h-4" />
              Start
            </button>{/if}

          <!-- Clear button -->
          <button
            onclick={() => clearMutation.mutate()}
            disabled={clearMutation.isPending || entries.length === 0}
            class="flex items-center gap-1.5 px-3 py-1.5 text-sm bg-bambu-dark-tertiary text-bambu-gray hover:text-white hover:bg-bambu-dark-secondary rounded transition-colors disabled:opacity-50"
          >
            <Trash2 class="w-4 h-4" />
            Clear
          </button>

          <!-- Refresh button -->
          <button
            aria-label="Refresh logs"
            onclick={() => refetch()}
            disabled={isLoading}
            class="flex items-center gap-1.5 px-3 py-1.5 text-sm bg-bambu-dark-tertiary text-bambu-gray hover:text-white hover:bg-bambu-dark-secondary rounded transition-colors disabled:opacity-50"
          >
            <RefreshCw class={`w-4 h-4 ${isLoading ? 'animate-spin' : ''}`} />
          </button>

          <div class="flex-1"></div>

          <!-- Auto-scroll toggle -->
          <label class="flex items-center gap-2 text-sm text-bambu-gray cursor-pointer">
            <input
              type="checkbox"
              checked={autoScroll}
              onchange={(e) => (autoScroll = e.currentTarget.checked)}
              class="rounded border-bambu-dark-tertiary bg-bambu-dark-tertiary"
            />
            Auto-scroll
          </label>

          <!-- Entry count -->
          <span class="text-sm text-bambu-gray">
            {data?.filtered_count ?? 0}/{data?.total_in_file ?? 0}
          </span>
        </div>

        <!-- Search and Filter Row -->
        <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
          <!-- Search input -->
          <div class="relative min-w-0 sm:flex-1">
            <Search class="absolute left-2.5 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              type="text"
              placeholder="Search message or logger name..."
              value={searchQuery}
              oninput={(e) => (searchQuery = e.currentTarget.value)}
              class="w-full pl-8 pr-8 py-1.5 text-sm bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
            />
            {#if searchQuery}<button
                aria-label="Clear search"
                onclick={() => (searchQuery = '')}
                class="absolute right-1 top-1/2 -translate-y-1/2 p-1.5 text-bambu-gray hover:text-white"
              >
                <X class="w-4 h-4" />
              </button>{/if}
          </div>

          <!-- Level filter -->
          <div
            class="flex items-center gap-1 bg-bambu-dark-secondary rounded border border-bambu-dark-tertiary"
          >
            <button
              onclick={() => (levelFilter = 'ALL')}
              class={`px-2 py-1.5 text-xs rounded-l transition-colors ${
                levelFilter === 'ALL' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white'
              }`}
            >
              All
            </button>
            {#each LOG_LEVELS as level, idx (level)}
              <button
                onclick={() => (levelFilter = level)}
                class={`px-2 py-1.5 text-xs transition-colors flex items-center gap-1 ${
                  idx === LOG_LEVELS.length - 1 ? 'rounded-r' : ''
                } ${
                  levelFilter === level
                    ? `${levelColors[level]} bg-bambu-dark-tertiary`
                    : 'text-bambu-gray hover:text-white'
                }`}
              >
                {level}
              </button>
            {/each}
          </div>
        </div>
      </div>

      <!-- Log Content -->
      <div
        bind:this={logContainerRef}
        class="overflow-auto font-mono text-xs bg-black min-h-[300px] max-h-[500px]"
      >
        {#if entries.length === 0}<div
            class="flex flex-col items-center justify-center h-[300px] text-bambu-gray"
          >
            <p class="mb-2">No log entries found</p>
            <p class="text-sm">Log file may be empty or cleared</p>
          </div>{:else}<div class="divide-y divide-bambu-dark-tertiary/30">
            {#each displayEntries as log, index}
              {@const isEntryExpanded = expandedLogs.has(index)}
              {@const hasMultiLine = log.message.includes('\n')}
              <div
                role="button"
                tabindex={hasMultiLine ? 0 : -1}
                aria-expanded={isEntryExpanded}
                onkeydown={(e) => {
                  if (hasMultiLine && (e.key === 'Enter' || e.key === ' ')) {
                    e.preventDefault();
                    toggleExpand(index);
                  }
                }}
                class={`p-2 cursor-pointer hover:bg-bambu-dark-secondary/50 transition-colors ${
                  isEntryExpanded ? 'bg-bambu-dark-secondary/30' : ''
                }`}
                onclick={() => hasMultiLine && toggleExpand(index)}
              >
                <div class="flex items-start gap-2">
                  <span class="text-bambu-gray/70 shrink-0 w-20">
                    {formatTimestamp(log.timestamp)}
                  </span>
                  <span class="shrink-0">
                    {@render LevelIcon({ level: log.level })}
                  </span>
                  <span class="text-purple-400/80 shrink-0 max-w-[200px] truncate" title={log.logger_name}>
                    [{log.logger_name}]
                  </span>
                  <span
                    class={`flex-1 ${levelColors[log.level as LogLevel] || 'text-white/80'} ${
                      !isEntryExpanded && hasMultiLine ? 'truncate' : ''
                    }`}
                  >
                    {#if isEntryExpanded}<pre
                        class="whitespace-pre-wrap break-all">{log.message}</pre>{:else}{log.message.split(
                        '\n',
                      )[0]}{/if}
                  </span>
                  {#if hasMultiLine}<span class="text-bambu-gray/50 shrink-0">
                      {#if isEntryExpanded}<ChevronUp class="w-3.5 h-3.5" />{:else}<ChevronDown
                          class="w-3.5 h-3.5"
                        />{/if}
                    </span>{/if}
                </div>
              </div>
            {/each}
          </div>{/if}
      </div>

      <!-- Footer -->
      <div
        class="flex items-center justify-between p-3 border-t border-bambu-dark-tertiary text-sm text-bambu-gray"
      >
        {#if isStreaming}<span class="flex items-center gap-2">
            <span class="w-2 h-2 bg-green-500 rounded-full animate-pulse"></span>
            Auto-refreshing every 2 seconds
          </span>{:else}<span>Click Start to enable live log streaming</span>{/if}
      </div>
    </div>{/if}
</div>
