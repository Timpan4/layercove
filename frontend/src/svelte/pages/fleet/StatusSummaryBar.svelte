<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import { normalizePrintState } from '../../../utils/printerState';
  import { formatDuration } from '../../../utils/date';
  import { type Printer, type HMSError } from '../../../api/client';
  import { filterKnownHMSErrors } from './HMSErrorModalData';
  import { queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    printers,
  }: {
    printers: Printer[] | undefined;
  } = $props();
  let cacheTick = $state.raw(0);
  $effect(() => {
    void [queryClient];
    return untrack(() => {
      let pending = false;
      const unsubscribe = queryClient.getQueryCache().subscribe(() => {
        if (!pending) {
          pending = true;
          requestAnimationFrame(() => {
            cacheTick = cacheTick + 1;
            pending = false;
          });
        }
      });
      return () => unsubscribe();
    });
  });
  const { counts, nextFinish } = $derived.by(() => {
    void cacheTick;
    let printing = 0;
    let paused = 0;
    let finished = 0;
    let idle = 0;
    let offline = 0;
    let loading = 0;
    let error = 0;
    let nextPrinterName: string | null = null;
    let nextRemainingMin: number | null = null;
    let nextProgress: number = 0;
    printers?.forEach((printer) => {
      const status = queryClient.getQueryData<{
        connected: boolean;
        state: string | null;
        remaining_time: number | null;
        progress: number | null;
        hms_errors?: HMSError[];
      }>(queryKeys.printerStatus(printer.id));
      if (status === undefined) {
        loading++;
      } else if (!status.connected) {
        offline++;
      } else {
        const knownHmsCount =
          printer.provider !== 'moonraker' && status.hms_errors
            ? filterKnownHMSErrors(status.hms_errors).length
            : 0;
        if (knownHmsCount > 0) {
          error++;
        }
        switch (normalizePrintState(status.state)) {
          case 'preparing':
          case 'printing':
            printing++;
            if (status.remaining_time != null && status.remaining_time > 0) {
              if (nextRemainingMin === null || status.remaining_time < nextRemainingMin) {
                nextRemainingMin = status.remaining_time;
                nextPrinterName = printer.name;
                nextProgress = status.progress || 0;
              }
            }
            break;
          case 'paused':
            paused++;
            break;
          case 'finished':
            finished++;
            break;
          case 'failed':
            if (knownHmsCount > 0) {
            } else {
              finished++;
            }
            break;
          default:
            idle++;
            break;
        }
      }
    });
    return {
      counts: {
        printing,
        paused,
        finished,
        idle,
        offline,
        loading,
        error,
        total: printers?.length || 0,
      },
      nextFinish:
        nextPrinterName && nextRemainingMin
          ? {
              name: nextPrinterName,
              remainingMin: nextRemainingMin,
              progress: nextProgress,
            }
          : null,
    };
  });
  const badges: {
    count: number;
    dot: string;
    label: string;
  }[] = $derived([
    {
      count: counts.printing,
      dot: 'bg-bambu-green animate-pulse',
      label: $t('printers.status.printing').toLowerCase(),
    },
    {
      count: counts.paused,
      dot: 'bg-status-warning',
      label: $t('printers.status.paused', 'paused').toLowerCase(),
    },
    {
      count: counts.finished,
      dot: 'bg-blue-400',
      label: $t('printers.status.finished', 'finished').toLowerCase(),
    },
    {
      count: counts.idle,
      dot: counts.idle > 0 ? 'bg-bambu-green' : 'bg-gray-500',
      label: $t('printers.status.available').toLowerCase(),
    },
    {
      count: counts.error,
      dot: 'bg-status-error',
      label: $t('printers.status.problem').toLowerCase(),
    },
    {
      count: counts.offline,
      dot: 'bg-gray-400',
      label: $t('printers.status.offline').toLowerCase(),
    },
  ]);
</script>

{#if !!printers?.length}<div class="mt-1 flex flex-wrap items-center gap-4 gap-y-2 text-bambu-gray">
    {#each badges as { count, dot, label }}
      {#if count > 0}{#key label}<div class="flex items-center gap-1.5">
            <div class={`w-2 h-2 rounded-full ${dot}`}></div>
            <span class="text-bambu-gray">
              <span class="text-white font-medium">{count}</span>
              {label}
            </span>
          </div>{/key}{/if}
    {/each}
    {#if nextFinish}
      <div class="w-px h-4 bg-bambu-dark-tertiary"></div>
      <div class="flex flex-col gap-1 sm:flex-row sm:items-center sm:gap-2">
        <div class="flex items-center gap-2">
          <span class="text-bambu-green font-medium">{$t('printers.nextAvailable')}:</span>
          <span class="text-white font-medium">{nextFinish.name}</span>
        </div>
        <div class="flex items-center gap-2 w-full sm:w-auto">
          <div class="w-full sm:w-16 bg-bambu-dark-tertiary rounded-full h-1.5">
            <div
              class="bg-bambu-green h-1.5 rounded-full transition-all"
              style={inlineStyles({
                width: `${nextFinish.progress}%`,
              })}
            ></div>
          </div>
          <span class="text-white font-medium">{Math.round(nextFinish.progress)}%</span>
          <span class="text-bambu-gray">({formatDuration(nextFinish.remainingMin * 60)})</span>
        </div>
      </div>
    {/if}
  </div>{/if}
