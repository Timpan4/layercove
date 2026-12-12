<script lang="ts">
  import { backdrop } from './dom';

  import { X, Flame, Square, Box, TrendingUp, TrendingDown, Minus } from '@lucide/svelte';
  import { api, type HeaterSensorKind, type PrinterSensorHistoryResponse } from '../../../api/client';
  import { parseUTCDate, type TimeFormat } from '../../../utils/date';
  import { createQuery } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';
  import HistoryPlot from './HistoryPlot.svelte';

  interface HeaterHistoryModalProps {
    isOpen: boolean;
    onClose: () => void;
    printerId: number;
    printerName: string;
    initialKind?: HeaterSensorKind;
    availableKinds?: HeaterSensorKind[];
  }
  type TimeRange = '6h' | '24h' | '48h' | '7d';
  const TIME_RANGES: {
    value: TimeRange;
    label: string;
    hours: number;
  }[] = [
    {
      value: '6h',
      label: '6h',
      hours: 6,
    },
    {
      value: '24h',
      label: '24h',
      hours: 24,
    },
    {
      value: '48h',
      label: '48h',
      hours: 48,
    },
    {
      value: '7d',
      label: '7d',
      hours: 168,
    },
  ];
  const KIND_COLORS: Record<HeaterSensorKind, string> = {
    nozzle: '#fb923c',
    nozzle_2: '#f97316',
    bed: '#60a5fa',
    chamber: '#34d399',
  };
  const KIND_TARGET_COLORS: Record<HeaterSensorKind, string> = {
    nozzle: '#fed7aa',
    nozzle_2: '#fdba74',
    bed: '#bfdbfe',
    chamber: '#a7f3d0',
  };
  let {
    isOpen,
    onClose,
    printerId,
    printerName,
    initialKind = 'nozzle',
    availableKinds = ['nozzle', 'bed', 'chamber'],
  }: HeaterHistoryModalProps = $props();
  let timeRange = $state.raw<TimeRange>('24h');
  let kind = $state.raw<HeaterSensorKind>(untrack(() => initialKind));
  $effect(() => {
    void [initialKind];
    return untrack(() => {
      kind = initialKind;
    });
  });
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');
  $effect(() => {
    void [isOpen, onClose];
    return untrack(() => {
      if (!isOpen) return;
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  const hours = $derived(TIME_RANGES.find((r) => r.value === timeRange)?.hours || 24);
  const dataQuery = createQuery<PrinterSensorHistoryResponse>(() => ({
    queryKey: ['printer-sensor-history', printerId, hours, availableKinds.join(',')],
    queryFn: () => api.getPrinterSensorHistory(printerId, hours, availableKinds),
    enabled: isOpen,
    refetchInterval: 60000,
  }));
  const { data, isLoading, error } = $derived(dataQuery.current);
  const series = $derived(data?.series.find((s) => s.sensor_kind === kind));
  const rawPoints = $derived(
    (series?.data || []).map((p) => {
      const date = parseUTCDate(p.recorded_at) || new Date();
      return {
        time: date.getTime(),
        value: p.value,
        target: p.target,
      };
    }),
  );
  const domainStart = $derived(Date.now() - hours * 60 * 60 * 1000);
  const domainEnd = $derived(Date.now());
  const chartData = $derived.by(() => {
    const chartData = [...rawPoints];
    if (chartData.length > 0) {
      const first = chartData[0];
      if (first.time > domainStart) {
        chartData.unshift({
          ...first,
          time: domainStart,
        });
      }
      const last = chartData[chartData.length - 1];
      if (last.time < domainEnd) {
        chartData.push({
          ...last,
          time: domainEnd,
        });
      }
    }
    return chartData;
  });
  const lastPoint = $derived(chartData[chartData.length - 1]);
  const currentValue = $derived(lastPoint?.value);
  const currentTarget = $derived(lastPoint?.target);
  const getTrend = (values: (number | null)[]) => {
    const filtered = values.filter((v): v is number => v != null);
    if (filtered.length < 4) return 'stable';
    const firstQuarter = filtered.slice(0, Math.floor(filtered.length / 4));
    const lastQuarter = filtered.slice(-Math.floor(filtered.length / 4));
    const firstAvg = firstQuarter.reduce((a, b) => a + b, 0) / firstQuarter.length;
    const lastAvg = lastQuarter.reduce((a, b) => a + b, 0) / lastQuarter.length;
    const diff = lastAvg - firstAvg;
    if (Math.abs(diff) < 2) return 'stable';
    return diff > 0 ? 'up' : 'down';
  };
  const trend = $derived(getTrend(chartData.map((d) => d.value)));
  const modalBg = 'var(--bg-secondary)';
  const cardBg = 'var(--bg-primary)';
  const borderColor = 'var(--border-color)';
  const textPrimary = 'var(--text-primary)';
  const textSecondary = 'var(--text-secondary)';
  const axisColor = 'var(--text-muted)';
  const kindLabel = (k: HeaterSensorKind) => {
    switch (k) {
      case 'nozzle':
        return $t('printers.heaterHistory.nozzle', 'Nozzle');
      case 'nozzle_2':
        return $t('printers.heaterHistory.nozzle2', 'Nozzle 2');
      case 'bed':
        return $t('printers.heaterHistory.bed', 'Bed');
      case 'chamber':
        return $t('printers.heaterHistory.chamber', 'Chamber');
    }
  };
</script>

{#snippet TrendIcon({ trend }: { trend: string })}
  {#if trend === 'up'}<TrendingUp
      class="w-4 h-4 text-red-600 dark:text-red-400"
    />{:else}{#if trend === 'down'}<TrendingDown
        class="w-4 h-4 text-green-600 dark:text-green-400"
      />{:else}<Minus class="w-4 h-4 text-gray-400 dark:text-bambu-gray" />{/if}{/if}
{/snippet}
{#snippet KindIcon({ k }: { k: HeaterSensorKind })}
  {#if k === 'nozzle' || k === 'nozzle_2'}<Flame class="w-4 h-4" />{:else}{#if k === 'bed'}<Square
        class="w-4 h-4"
      />{:else}<Box class="w-4 h-4" />{/if}{/if}
{/snippet}
{#if !!isOpen}<div
    class="fixed inset-0 bg-black/50 flex items-center justify-center z-50"
    use:backdrop={onClose}
  >
    <div
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      class="rounded-xl w-full max-w-4xl max-h-[90vh] overflow-hidden shadow-xl"
      style={inlineStyles({
        backgroundColor: modalBg,
      })}
    >
      <div
        class="flex items-center justify-between px-6 py-4 border-b"
        style={inlineStyles({
          borderColor,
        })}
      >
        <div>
          <h2
            class="text-lg font-semibold"
            style={inlineStyles({
              color: textPrimary,
            })}
          >
            {$t('printers.heaterHistory.title', 'Heater History')}
          </h2>
          <p
            class="text-sm"
            style={inlineStyles({
              color: textSecondary,
            })}
          >
            {printerName}
          </p>
        </div>
        <button
          onclick={onClose}
          class="p-2 rounded-lg transition-colors"
          style={inlineStyles({
            color: textSecondary,
          })}
          aria-label={$t('common.close', 'Close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      <div class="p-6 space-y-6 overflow-y-auto max-h-[calc(90vh-80px)]">
        <div
          class="flex items-center justify-between max-[550px]:flex-col max-[550px]:items-start max-[550px]:gap-3"
        >
          <div
            class="inline-flex gap-1 rounded-lg p-1 max-w-full flex-wrap w-fit"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            {#each availableKinds as k (k)}
              <button
                onclick={() => (kind = k)}
                class={`flex items-center gap-2 px-3 py-1.5 text-sm rounded-md transition-colors ${kind === k ? 'text-white' : ''}`}
                style={inlineStyles(
                  kind === k
                    ? {
                        backgroundColor: KIND_COLORS[k],
                      }
                    : {
                        color: textSecondary,
                      },
                )}
              >
                {@render KindIcon({ k: k })}
                {kindLabel(k)}
              </button>
            {/each}
          </div>

          <div
            class="inline-flex gap-1 rounded-lg p-1 max-w-full flex-wrap w-fit"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            {#each TIME_RANGES as range (range.value)}
              <button
                onclick={() => (timeRange = range.value)}
                class={`px-3 py-1 text-sm rounded-md transition-colors ${timeRange === range.value ? 'bg-bambu-green text-white' : ''}`}
                style={inlineStyles(
                  timeRange !== range.value
                    ? {
                        color: textSecondary,
                      }
                    : undefined,
                )}
              >
                {range.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="grid grid-cols-4 gap-4 max-[550px]:grid-cols-2">
          <div
            class="rounded-lg p-4"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            <p
              class="text-xs"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.current', 'Current')}
            </p>
            <div class="flex items-center gap-2">
              <p
                class="text-2xl font-bold"
                style={inlineStyles({
                  color: KIND_COLORS[kind],
                })}
              >
                {currentValue != null ? `${Math.round(currentValue)}°C` : '—'}
              </p>
              {@render TrendIcon({ trend: trend })}
            </div>
            {#if currentTarget != null && currentTarget > 0}<p
                class="text-xs mt-1"
                style={inlineStyles({
                  color: textSecondary,
                })}
              >
                {$t('common.target', 'Target')}: {Math.round(currentTarget)}°C
              </p>{/if}
          </div>
          <div
            class="rounded-lg p-4"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            <p
              class="text-xs"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.average', 'Average')}
            </p>
            <p
              class="text-2xl font-bold"
              style={inlineStyles({
                color: textPrimary,
              })}
            >
              {series?.avg_value != null ? `${series.avg_value}°C` : '—'}
            </p>
          </div>
          <div
            class="rounded-lg p-4"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            <p
              class="text-xs"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.min', 'Min')}
            </p>
            <p
              class="text-2xl font-bold"
              style={inlineStyles({
                color: textPrimary,
              })}
            >
              {series?.min_value != null ? `${Math.round(series.min_value)}°C` : '—'}
            </p>
          </div>
          <div
            class="rounded-lg p-4"
            style={inlineStyles({
              backgroundColor: cardBg,
            })}
          >
            <p
              class="text-xs"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.max', 'Max')}
            </p>
            <p
              class="text-2xl font-bold"
              style={inlineStyles({
                color: textPrimary,
              })}
            >
              {series?.max_value != null ? `${Math.round(series.max_value)}°C` : '—'}
            </p>
          </div>
        </div>

        <div
          class="rounded-lg p-4"
          style={inlineStyles({
            backgroundColor: cardBg,
          })}
        >
          {#if isLoading}<div
              class="h-64 flex items-center justify-center"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.loading', 'Loading...')}
            </div>{:else}{#if error}<div
                class="h-64 flex items-center justify-center text-red-700 dark:text-red-400"
              >
                {$t('printers.heaterHistory.error', 'Failed to load history')}
              </div>{:else}{#if chartData.length === 0}<div
                  class="h-64 flex items-center justify-center"
                  style={inlineStyles({
                    color: textSecondary,
                  })}
                >
                  {$t('printers.heaterHistory.empty', 'No data recorded yet')}
                </div>{:else}<HistoryPlot
                  {timeFormat}
                  {axisColor}
                  {hours}
                  points={chartData}
                  color={KIND_COLORS[kind]}
                  targetColor={KIND_TARGET_COLORS[kind]}
                  label={$t('common.current', 'Current')}
                  unit="°C"
                />{/if}{/if}{/if}
        </div>
      </div>
    </div>
  </div>{/if}
