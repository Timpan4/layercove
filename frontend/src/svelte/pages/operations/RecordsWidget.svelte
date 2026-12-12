<script lang="ts">
  import { Package, Clock, DollarSign, Zap, Calendar } from '@lucide/svelte';
  import { type ArchiveSlim } from '../../../api/client';
  import { t as translate } from '../../i18n';
  import { parseUTCDate, formatDuration } from '../../../utils/date';
  import { formatWeight } from '../../../utils/weight';
  const t = $derived($translate);

  let { archives, currency }: { archives: ArchiveSlim[]; currency: string } = $props();
  const records = $derived.by(() => {
    const result: Array<{
      icon: typeof Clock;
      iconColor: string;
      label: string;
      value: string;
      detail: string | null;
    }> = [];

    if (archives.length === 0) return result;

    // Find the archive with the highest value for a given field
    const findMax = (
      getter: (a: ArchiveSlim) => number | null | undefined,
    ): { archive: ArchiveSlim | null; value: number } => {
      let best: ArchiveSlim | null = null;
      let bestVal = 0;
      archives.forEach((a) => {
        const v = getter(a);
        if (v && v > bestVal) {
          bestVal = v;
          best = a;
        }
      });
      return { archive: best, value: bestVal };
    };

    // Only completed prints qualify as the "longest" record. Pre-#1390 this
    // happened implicitly because the slim endpoint returned null
    // actual_time_seconds for non-completed rows; that gate moved up to the
    // backend so failed/cancelled prints now carry their elapsed duration
    // (Quick Stats Print Time needs that), but a partially-completed 20-hour
    // run shouldn't outrank a successful 18-hour print here.
    const longest = findMax((a) => (a.status === 'completed' ? a.actual_time_seconds : null));
    if (longest.archive) {
      result.push({
        icon: Clock,
        iconColor: 'text-blue-600 dark:text-blue-400',
        label: t('stats.longestPrint'),
        value: formatDuration(longest.value),
        detail: longest.archive.print_name || null,
      });
    }

    const heaviest = findMax((a) => a.filament_used_grams);
    if (heaviest.archive) {
      result.push({
        icon: Package,
        iconColor: 'text-orange-600 dark:text-orange-400',
        label: t('stats.heaviestPrint'),
        value: formatWeight(heaviest.value),
        detail: heaviest.archive.print_name || null,
      });
    }

    const costliest = findMax((a) => a.cost);
    if (costliest.archive) {
      result.push({
        icon: DollarSign,
        iconColor: 'text-green-600 dark:text-green-400',
        label: t('stats.mostExpensivePrint'),
        value: `${currency}${costliest.value.toFixed(2)}`,
        detail: costliest.archive.print_name || null,
      });
    }

    // Busiest day
    const dayCounts = new Map<string, number>();
    archives.forEach((a) => {
      const date = parseUTCDate(a.created_at) || new Date(a.created_at);
      const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
      dayCounts.set(key, (dayCounts.get(key) || 0) + 1);
    });
    let busiestDay = '';
    let busiestCount = 0;
    dayCounts.forEach((count, day) => {
      if (count > busiestCount) {
        busiestCount = count;
        busiestDay = day;
      }
    });
    if (busiestCount > 1) {
      result.push({
        icon: Calendar,
        iconColor: 'text-purple-600 dark:text-purple-400',
        label: t('stats.busiestDay'),
        value: `${busiestCount} ${t('common.prints')}`,
        detail: (() => {
          const [y, m, d] = busiestDay.split('-').map(Number);
          return new Date(y, m - 1, d).toLocaleDateString(undefined, {
            month: 'short',
            day: 'numeric',
            year: 'numeric',
          });
        })(),
      });
    }

    // Success streak
    const sorted = [...archives]
      .filter((a) => a.status === 'completed' || a.status === 'failed')
      .sort(
        (a, b) =>
          new Date(b.completed_at || b.created_at).getTime() - new Date(a.completed_at || a.created_at).getTime(),
      );
    let streak = 0;
    for (const a of sorted) {
      if (a.status === 'completed') streak++;
      else break;
    }
    if (streak > 0) {
      result.push({
        icon: Zap,
        iconColor: 'text-yellow-600 dark:text-yellow-400',
        label: t('stats.successStreak'),
        value: `${streak}`,
        detail: streak === 1 ? t('stats.streakPrint') : t('stats.streakPrints', { count: streak }),
      });
    }

    return result;
  });
</script>

{#if records.length === 0}
  <p class="text-bambu-gray text-center py-4">{t('stats.noArchiveData')}</p>
{:else}
  <div class="space-y-3">
    {#each records as record}
      <div class="flex items-center gap-3">
        <div class={`p-1.5 rounded-lg bg-bambu-dark ${record.iconColor}`}><record.icon class="w-4 h-4" /></div>
        <div class="flex-1 min-w-0">
          <p class="text-xs text-bambu-gray">{record.label}</p>
          <div class="flex items-baseline gap-2">
            <span class="text-sm font-bold text-white">{record.value}</span>
            {#if record.detail}
              <span class="text-xs text-bambu-gray truncate">{record.detail}</span>
            {/if}
          </div>
        </div>
      </div>
    {/each}
  </div>
{/if}
