<script lang="ts">
  import { t as translate } from '../../i18n';
  import { type Metric } from './metrics';
  const t = $derived($translate);

  const METRICS: Metric[] = ['weight', 'prints', 'time'];

  interface MetricToggleProps {
    label: string;
    value: Metric;
    onChange: (metric: Metric) => void;
    exclude?: Metric[];
  }
  let { label, value, onChange, exclude }: MetricToggleProps = $props();
  const labels: Record<Metric, string> = $derived({
    weight: t('stats.filamentByWeight'),
    prints: t('stats.filamentByPrints'),
    time: t('stats.filamentByTime'),
  });
  const metrics = $derived(exclude ? METRICS.filter((m) => !exclude.includes(m)) : METRICS);
</script>

<div role="group" aria-label={label} class="flex flex-wrap gap-0.5 bg-bambu-dark rounded-lg p-0.5">
  {#each metrics as m (m)}
    <button
      aria-pressed={value === m}
      onclick={() => onChange(m)}
      class={`px-2 py-0.5 text-xs rounded-md transition-colors ${
        value === m ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white'
      }`}
    >
      {labels[m]}
    </button>
  {/each}
</div>
