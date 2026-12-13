<script lang="ts">
  import { Target } from '@lucide/svelte';
  import { t as translate } from '../../i18n';
  const t = $derived($translate);

  let {
    stats,
    printerMap,
    size = 1,
  }: {
    stats:
      | {
          average_time_accuracy: number | null;
          time_accuracy_by_printer: Record<string, number> | null;
        }
      | undefined;
    printerMap: Map<string, string>;
    size?: 1 | 2 | 4;
  } = $props();
  const accuracy = $derived(stats?.average_time_accuracy ?? 0);
  const displayValue = $derived(Math.min(150, Math.max(50, accuracy)));
  const normalizedForGauge = $derived(((displayValue - 50) / 100) * 100);
  const getColor = (acc: number) => {
    if (acc >= 95 && acc <= 105) return '#00ae42'; // Green - within 5%
    if (acc > 105) return '#3b82f6'; // Blue - faster than expected
    return '#f97316'; // Orange - slower than expected
  };
  const color = $derived(getColor(accuracy));
  const deviation = $derived(accuracy - 100);
  const gaugeSize = $derived(size === 1 ? 112 : size === 2 ? 128 : 144);
  const radius = $derived(gaugeSize / 2 - 8);
  const circumference = $derived(radius * 2 * Math.PI);
  const maxPrinters = $derived(size === 1 ? 3 : size === 2 ? 6 : 999);
  const printerEntries = $derived(
    stats?.time_accuracy_by_printer ? Object.entries(stats.time_accuracy_by_printer).slice(0, maxPrinters) : [],
  );
</script>

{#if stats?.average_time_accuracy == null}
  <div class="flex items-center justify-center h-full">
    <p class="text-bambu-gray text-center py-4">{t('stats.noTimeAccuracyData')}</p>
  </div>
{:else}
  <div class="flex items-center gap-6">
    <div class="relative flex-shrink-0" style:width={gaugeSize + 'px'} style:height={gaugeSize + 'px'}>
      <svg class="w-full h-full -rotate-90">
        <circle cx={gaugeSize / 2} cy={gaugeSize / 2} r={radius} fill="none" stroke="#3d3d3d" stroke-width="10"
        ></circle>
        <circle
          cx={gaugeSize / 2}
          cy={gaugeSize / 2}
          r={radius}
          fill="none"
          stroke={color}
          stroke-width="10"
          stroke-linecap="round"
          stroke-dasharray={`${(normalizedForGauge / 100) * circumference} ${circumference}`}
        ></circle>
      </svg>
      <div class="absolute inset-0 flex flex-col items-center justify-center">
        <span class={`font-bold text-white ${size >= 2 ? 'text-2xl' : 'text-xl'}`}>
          {accuracy.toFixed(0)}%
        </span>
        <span
          class={`text-xs ${deviation >= 0 ? 'text-blue-700 dark:text-blue-400' : 'text-orange-700 dark:text-orange-400'}`}
        >
          {deviation >= 0 ? '+' : ''}{deviation.toFixed(0)}%
        </span>
      </div>
    </div>
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2 text-xs text-bambu-gray">
        <Target class="w-3 h-3 flex-shrink-0" />
        <span>{t('stats.perfectEstimate')}</span>
      </div>
      {#if printerEntries.length > 0}
        <div
          class={`mt-2 ${size === 4 ? 'grid grid-cols-3 gap-x-6 gap-y-1' : size === 2 ? 'grid grid-cols-2 gap-x-6 gap-y-1' : 'space-y-1'}`}
        >
          {#each printerEntries as [printerId, acc] (printerId)}
            <div class="flex min-w-0 items-center gap-2 text-xs">
              <span class="min-w-0 text-bambu-gray truncate max-w-[100px]">
                {printerMap.get(printerId) || `${t('common.printer')} ${printerId}`}
              </span>
              <span
                class={`flex-shrink-0 font-medium ${
                  acc >= 95 && acc <= 105
                    ? 'text-status-ok'
                    : acc > 105
                      ? 'text-blue-700 dark:text-blue-400'
                      : 'text-status-warning'
                }`}
              >
                {acc.toFixed(0)}%
              </span>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{/if}
