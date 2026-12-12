<script lang="ts">
  import { AlertTriangle, ShoppingCart } from '@lucide/svelte';
  import { t as translations } from '../../i18n';
  import { type SkuForecast, formatDate } from './ForecastPanelTypes';

  let { forecast: f, onCart }: { forecast: SkuForecast; onCart?: () => void } = $props();
  const t = $derived($translations);
  const label = $derived(
    [f.group.brand, f.group.material, f.group.subtype, f.group.colorName].filter(Boolean).join(' '),
  );
  const isBreak = $derived(f.stockBreakAlert);
</script>

<div
  class={`flex items-center gap-3 px-4 py-3 rounded-lg border text-sm ${
    isBreak
      ? 'bg-red-50 dark:bg-red-500/10 border-red-300 dark:border-red-500/30 text-red-700 dark:text-red-300'
      : 'bg-yellow-50 dark:bg-yellow-500/10 border-yellow-300 dark:border-yellow-500/30 text-yellow-700 dark:text-yellow-300'
  }`}
>
  <AlertTriangle class="w-4 h-4 flex-shrink-0" />
  <div class="flex-1 min-w-0">
    <span class="font-medium">{label}</span>
    {#if isBreak}<span class="ml-2 text-xs opacity-80">
        {t('forecast.stockBreakRisk')} — {t('forecast.stockBreakDetail', {
          days: f.daysRemaining,
          lt: f.effectiveLeadTimeDays,
        })}
      </span>{:else}<span class="ml-2 text-xs opacity-80">
        {t('forecast.reorderNow')} — {t('forecast.reorderTriggerPassed', {
          date: f.reorderTriggerDate ? formatDate(f.reorderTriggerDate) : '—',
        })}
      </span>{/if}
  </div>
  {#if onCart}<button
    onclick={onCart}
    class="flex items-center gap-1.5 px-2.5 py-1 rounded border border-current text-xs opacity-70 hover:opacity-100 transition-opacity"
  >
    <ShoppingCart class="w-3 h-3" />
    {t('forecast.order')}
  </button>{/if}
</div>
