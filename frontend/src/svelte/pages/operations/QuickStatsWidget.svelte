<script lang="ts">
  import { Package, Clock, DollarSign, Zap, AlertTriangle } from '@lucide/svelte';
  import { t as translate } from '../../i18n';
  import { formatWeight, resolveFilamentGrams } from '../../../utils/weight';
  import { type SpoolFallback, spoolFallbackGrams, untrackedFilamentLabel } from '../../../utils/spoolFallback';
  const t = $derived($translate);

  type QuickStatItem = {
    icon: typeof Package;
    color: string;
    label: string;
    value: string;
    caption?: string;
    warning?: boolean;
    tooltip?: string;
  };
  let {
    stats,
    currency,
    spoolFallback,
    showEnergy,
  }: {
    stats:
      | {
          total_prints: number;
          successful_prints: number;
          failed_prints: number;
          total_print_time_hours: number;
          total_filament_grams: number;
          total_cost: number;
          total_energy_kwh: number;
          total_energy_cost: number;
          energy_data_warming_up?: boolean;
        }
      | undefined;
    currency: string;
    spoolFallback: SpoolFallback | undefined;
    showEnergy: boolean;
  } = $props();
  const warmingUp = $derived(stats?.energy_data_warming_up === true);
  const warmingUpTooltip = $derived(warmingUp ? t('stats.energyWarmingUpTooltip') : undefined);
  const filament = $derived(
    resolveFilamentGrams(stats?.total_filament_grams || 0, spoolFallbackGrams(spoolFallback)),
  );
  const untrackedLabel = $derived(untrackedFilamentLabel(t, spoolFallback));
  const coreItems: QuickStatItem[] = $derived([
    {
      icon: Package,
      color: 'text-bambu-green',
      label: t('stats.totalPrints'),
      value: `${stats?.total_prints || 0}`,
    },
    {
      icon: Clock,
      color: 'text-blue-600 dark:text-blue-400',
      label: t('stats.printTime'),
      value: `${stats?.total_print_time_hours?.toFixed(1) ?? '0'}h`,
    },
    {
      icon: Package,
      color: 'text-orange-600 dark:text-orange-400',
      label: t('stats.filamentUsed'),
      value: filament ? formatWeight(filament.grams) : untrackedLabel,
      caption: filament?.fromSpool ? t('stats.fromSpoolTracking') : undefined,
    },
    {
      icon: DollarSign,
      color: 'text-green-600 dark:text-green-400',
      label: t('stats.filamentCost'),
      value: `${currency} ${stats?.total_cost?.toFixed(2) ?? '0.00'}`,
    },
  ]);
  const energyItems: QuickStatItem[] = $derived([
    {
      icon: Zap,
      color: 'text-yellow-600 dark:text-yellow-400',
      label: t('stats.energyUsed'),
      value: `${stats?.total_energy_kwh?.toFixed(3) ?? '0.000'} kWh`,
      warning: warmingUp,
      tooltip: warmingUpTooltip,
    },
    {
      icon: DollarSign,
      color: 'text-yellow-500',
      label: t('stats.energyCost'),
      value: `${currency} ${stats?.total_energy_cost?.toFixed(2) ?? '0.00'}`,
      warning: warmingUp,
      tooltip: warmingUpTooltip,
    },
  ]);
  const items = $derived(showEnergy ? [...coreItems, ...energyItems] : coreItems);
</script>

<div class="grid grid-cols-2 sm:grid-cols-3 gap-4">
  {#each items as item (item.label)}
    <div class="flex items-start gap-3" title={item.tooltip}>
      <div class={`p-2 rounded-lg bg-bambu-dark ${item.color}`}><item.icon class="w-5 h-5" /></div>
      <div>
        <p class="text-xs text-bambu-gray flex items-center gap-1">
          {item.label}
          {#if item.warning}
            <AlertTriangle class="w-3 h-3 text-yellow-600 dark:text-yellow-400" aria-label={item.tooltip} />
          {/if}
        </p>
        <p class="text-xl font-bold text-white">{item.value}</p>
        {#if item.caption}
          <p class="text-xs text-bambu-gray">{item.caption}</p>
        {/if}
      </div>
    </div>
  {/each}
</div>
