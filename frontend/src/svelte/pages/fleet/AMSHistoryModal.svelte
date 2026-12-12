<script lang="ts">
  import { backdrop } from './dom';

  import { X, Droplets, Thermometer, TrendingUp, TrendingDown, Minus } from '@lucide/svelte';
  import { api, type AMSHistoryResponse } from '../../../api/client';
  import { parseUTCDate, type TimeFormat } from '../../../utils/date';
  import { createQuery } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';
  import HistoryPlot from './HistoryPlot.svelte';

  interface AMSHistoryModalProps {
    isOpen: boolean;
    onClose: () => void;
    printerId: number;
    printerName: string;
    amsId: number;
    amsLabel: string;
    initialMode?: 'humidity' | 'temperature';
    thresholds?: {
      humidityGood: number;
      humidityFair: number;
      tempGood: number;
      tempFair: number;
    };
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
  let {
    isOpen,
    onClose,
    printerId,
    printerName,
    amsId,
    amsLabel,
    initialMode = 'humidity',
    thresholds,
  }: AMSHistoryModalProps = $props();
  let timeRange = $state.raw<TimeRange>('24h');
  let mode = $state.raw<'humidity' | 'temperature'>(untrack(() => initialMode));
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
  const dataQuery = createQuery<AMSHistoryResponse>(() => ({
    queryKey: ['ams-history', printerId, amsId, hours],
    queryFn: () => api.getAMSHistory(printerId, amsId, hours),
    enabled: isOpen,
    refetchInterval: 60000,
  }));
  const { data, isLoading, error } = $derived(dataQuery.current);
  const rawPoints = $derived(
    data?.data.map((point) => {
      const date = parseUTCDate(point.recorded_at) || new Date();
      return {
        time: date.getTime(),
        humidity: point.humidity,
        temperature: point.temperature,
      };
    }) || [],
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
  const humidityGood = $derived(thresholds?.humidityGood || 40);
  const humidityFair = $derived(thresholds?.humidityFair || 60);
  const tempGood = $derived(thresholds?.tempGood || 30);
  const tempFair = $derived(thresholds?.tempFair || 35);
  const lastPoint = $derived(chartData[chartData.length - 1]);
  const currentHumidity = $derived(lastPoint?.humidity);
  const currentTemp = $derived(lastPoint?.temperature);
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
  const humidityTrend = $derived(getTrend(chartData.map((d) => d.humidity)));
  const tempTrend = $derived(getTrend(chartData.map((d) => d.temperature)));
  const getHumidityColor = (value: number | undefined | null) => {
    if (value == null) return '#9ca3af';
    if (value <= humidityGood) return '#22a352';
    if (value <= humidityFair) return '#d4a017';
    return '#c62828';
  };
  const getTempColor = (value: number | undefined | null) => {
    if (value == null) return '#9ca3af';
    if (value <= tempGood) return '#22a352';
    if (value <= tempFair) return '#d4a017';
    return '#c62828';
  };
  const modalBg = 'var(--bg-secondary)';
  const cardBg = 'var(--bg-primary)';
  const borderColor = 'var(--border-color)';
  const textPrimary = 'var(--text-primary)';
  const textSecondary = 'var(--text-secondary)';
  const axisColor = 'var(--text-muted)';
</script>

{#snippet TrendIcon({ trend }: { trend: string })}
  {#if trend === 'up'}<TrendingUp
      class="w-4 h-4 text-red-600 dark:text-red-400"
    />{:else}{#if trend === 'down'}<TrendingDown
        class="w-4 h-4 text-green-600 dark:text-green-400"
      />{:else}<Minus class="w-4 h-4 text-gray-400 dark:text-bambu-gray" />{/if}{/if}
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
            {amsLabel}
            {$t('common.history', 'History')}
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
            <button
              onclick={() => (mode = 'humidity')}
              class={`flex items-center gap-2 px-3 py-1.5 text-sm rounded-md transition-colors ${mode === 'humidity' ? 'bg-blue-600 text-white' : ''}`}
              style={inlineStyles(
                mode !== 'humidity'
                  ? {
                      color: textSecondary,
                    }
                  : undefined,
              )}
            >
              <Droplets class="w-4 h-4" />
              {$t('common.humidity', 'Humidity')}
            </button>
            <button
              onclick={() => (mode = 'temperature')}
              class={`flex items-center gap-2 px-3 py-1.5 text-sm rounded-md transition-colors ${mode === 'temperature' ? 'bg-orange-600 text-white' : ''}`}
              style={inlineStyles(
                mode !== 'temperature'
                  ? {
                      color: textSecondary,
                    }
                  : undefined,
              )}
            >
              <Thermometer class="w-4 h-4" />
              {$t('common.temperature', 'Temperature')}
            </button>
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
          {#if mode === 'humidity'}
            <div
              class="rounded-lg p-4 max-[550px]:order-2"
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
                    color: getHumidityColor(currentHumidity),
                  })}
                >
                  {currentHumidity != null ? `${currentHumidity}%` : '—'}
                </p>
                {@render TrendIcon({ trend: humidityTrend })}
              </div>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-4"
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
                {data?.avg_humidity != null ? `${data.avg_humidity}%` : '—'}
              </p>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-1"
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
              <p class="text-2xl font-bold text-green-500">
                {data?.min_humidity != null ? `${data.min_humidity}%` : '—'}
              </p>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-3"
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
              <p class="text-2xl font-bold text-red-500">
                {data?.max_humidity != null ? `${data.max_humidity}%` : '—'}
              </p>
            </div>
          {:else}
            <div
              class="rounded-lg p-4 max-[550px]:order-2"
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
                    color: getTempColor(currentTemp),
                  })}
                >
                  {currentTemp != null ? `${currentTemp}°C` : '—'}
                </p>
                {@render TrendIcon({ trend: tempTrend })}
              </div>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-4"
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
                {data?.avg_temperature != null ? `${data.avg_temperature}°C` : '—'}
              </p>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-1"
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
              <p class="text-2xl font-bold text-blue-500">
                {data?.min_temperature != null ? `${data.min_temperature}°C` : '—'}
              </p>
            </div>
            <div
              class="rounded-lg p-4 max-[550px]:order-3"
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
              <p class="text-2xl font-bold text-red-500">
                {data?.max_temperature != null ? `${data.max_temperature}°C` : '—'}
              </p>
            </div>
          {/if}
        </div>

        <div
          class="rounded-lg p-4"
          style={inlineStyles({
            backgroundColor: cardBg,
          })}
        >
          {#if isLoading}<div
              class="h-[300px] flex items-center justify-center"
              style={inlineStyles({
                color: textSecondary,
              })}
            >
              {$t('common.loading', 'Loading...')}
            </div>{:else}{#if error}<div class="h-[300px] flex items-center justify-center text-red-500">
                {$t('common.error', 'Error loading data')}
              </div>{:else}{#if chartData.length === 0}<div
                  class="h-[300px] flex items-center justify-center"
                  style={inlineStyles({
                    color: textSecondary,
                  })}
                >
                  {$t('common.noData', 'No data available for this time range')}
                </div>{:else}<HistoryPlot
                  {timeFormat}
                  {axisColor}
                  {hours}
                  points={chartData.map((d) => ({ time: d.time, value: d[mode] }))}
                  color={mode === 'humidity' ? '#3b82f6' : '#f97316'}
                  label={mode === 'humidity'
                    ? $t('printers.amsHistory.humidity', 'Humidity')
                    : $t('printers.amsHistory.temperature', 'Temperature')}
                  unit={mode === 'humidity' ? '%' : '°C'}
                  thresholds={mode === 'humidity' ? [humidityGood, humidityFair] : [tempGood, tempFair]}
                />{/if}{/if}{/if}
        </div>

        <div
          class="text-xs text-center"
          style={inlineStyles({
            color: textSecondary,
          })}
        >
          {$t('amsHistory.recordingInfo', 'Data is recorded every 5 minutes while the printer is connected')}
        </div>
      </div>
    </div>
  </div>{/if}
