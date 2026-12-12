<script lang="ts">
  import { CheckCircle, XCircle, Ban } from '@lucide/svelte';
  import { t as translate } from '../../i18n';
  const t = $derived($translate);

  let {
    stats,
    printerMap,
    size = 1,
  }: {
    stats:
      | {
          total_prints: number;
          successful_prints: number;
          failed_prints: number;
          cancelled_prints?: number;
          prints_by_printer: Record<string, number>;
        }
      | undefined;
    printerMap: Map<string, string>;
    size?: 1 | 2 | 4;
  } = $props();
  const outcomePrints = $derived((stats?.successful_prints || 0) + (stats?.failed_prints || 0));
  const successRate = $derived(
    outcomePrints ? Math.round(((stats?.successful_prints || 0) / outcomePrints) * 100) : 0,
  );
  const gaugeSize = $derived(size === 1 ? 112 : size === 2 ? 128 : 144);
  const radius = $derived(gaugeSize / 2 - 8);
  const circumference = $derived(radius * 2 * Math.PI);
</script>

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
        stroke="#00ae42"
        stroke-width="10"
        stroke-linecap="round"
        stroke-dasharray={`${(successRate / 100) * circumference} ${circumference}`}
      ></circle>
    </svg>
    <div class="absolute inset-0 flex items-center justify-center">
      <span class={`font-bold text-white ${size >= 2 ? 'text-2xl' : 'text-xl'}`}>
        {successRate}%
      </span>
    </div>
  </div>
  <div class="flex-1 min-w-0">
    <div class="space-y-2">
      <div class="flex items-center gap-2">
        <CheckCircle class="w-4 h-4 text-status-ok flex-shrink-0" />
        <span class="text-sm text-bambu-gray">{t('stats.successful')}</span>
        <span class="text-sm text-white font-medium">{stats?.successful_prints || 0}</span>
      </div>
      <div class="flex items-center gap-2">
        <XCircle class="w-4 h-4 text-status-error flex-shrink-0" />
        <span class="text-sm text-bambu-gray">{t('stats.failed')}</span>
        <span class="text-sm text-white font-medium">{stats?.failed_prints || 0}</span>
      </div>
      <div class="flex items-center gap-2">
        <Ban class="w-4 h-4 text-status-warning flex-shrink-0" />
        <span class="text-sm text-bambu-gray">{t('stats.cancelled')}</span>
        <span class="text-sm text-white font-medium">{stats?.cancelled_prints || 0}</span>
      </div>
    </div>
    {#if size >= 2 && stats?.prints_by_printer && Object.keys(stats.prints_by_printer).length > 0}
      <div class="mt-4 pt-4 border-t border-bambu-dark-tertiary">
        <p class="text-xs text-bambu-gray font-medium mb-2">{t('stats.printsByPrinter')}</p>
        <div
          class={`grid gap-x-6 gap-y-1 ${size === 4 ? 'grid-cols-3' : 'grid-cols-2'}`}
          style:width={'fit-content'}
        >
          {#each Object.entries(stats.prints_by_printer) as [printerId, count] (printerId)}
            <div class="flex items-center gap-3 text-sm">
              <span class="text-bambu-gray truncate max-w-[120px]">
                {printerMap.get(printerId) || `${t('common.printer')} ${printerId}`}
              </span>
              <span class="text-white font-medium">{count}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>
