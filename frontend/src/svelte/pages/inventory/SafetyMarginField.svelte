<script lang="ts">
  import { Info, Edit2 } from '@lucide/svelte';
  import { t as translations } from '../../i18n';

  let {
    value,
    unit,
    editing,
    inputValue,
    dailyRateG,
    onInputChange,
    onUnitChange,
    onEdit,
    onSave,
    onCancel,
    isPending,
    saveLabel = 'Save',
    cancelLabel = 'Cancel',
    safetyMarginLabel = 'Safety Margin',
  }: {
    value: number;
    unit: 'days' | 'g';
    editing: boolean;
    inputValue: string;
    dailyRateG: number | null;
    onInputChange: (v: string) => void;
    onUnitChange: (u: 'days' | 'g') => void;
    onEdit: () => void;
    onSave: () => void;
    onCancel: () => void;
    isPending: boolean;
    saveLabel?: string;
    cancelLabel?: string;
    safetyMarginLabel?: string;
  } = $props();
  const t = $derived($translations);
  const displayG = $derived(
    unit === 'g' ? value : dailyRateG !== null ? Math.round(dailyRateG * value) : null,
  );
  const hint = $derived(
    unit === 'days'
      ? t('forecast.safetyMarginHintDays', {
          approx: displayG !== null ? t('forecast.safetyMarginHintDaysApprox', { g: displayG }) : '',
        })
      : t('forecast.safetyMarginHintG', {
          approx:
            dailyRateG !== null && dailyRateG > 0
              ? t('forecast.safetyMarginHintGApprox', { days: Math.round(value / dailyRateG) })
              : '',
        }),
  );
</script>

<div class="bg-bambu-dark-tertiary/40 rounded-lg p-3 space-y-1">
  <div class="flex items-center gap-1.5">
    <span class="text-xs font-medium text-white">{safetyMarginLabel}</span>
    <span title={hint}><Info class="w-3 h-3 text-bambu-gray/50" /></span>
  </div>
  {#if editing}<form
      class="flex items-center gap-2 flex-wrap"
      onsubmit={(e) => {
        e.preventDefault();
        onSave();
      }}
    >
      <input
        type="number"
        min={0}
        max={unit === 'g' ? 10000 : 365}
        value={inputValue}
        oninput={(e) => onInputChange(e.currentTarget.value)}
        class="w-20 px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-sm text-white focus:outline-none focus:border-bambu-green"
        {@attach (node) => node.focus()}
        disabled={isPending}
      />

      <div
        class="flex bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded overflow-hidden text-xs"
      >
        <button
          type="button"
          onclick={() => onUnitChange('days')}
          class={`px-2 py-1 transition-colors ${unit === 'days' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white'}`}
          >days</button
        >
        <button
          type="button"
          onclick={() => onUnitChange('g')}
          class={`px-2 py-1 transition-colors ${unit === 'g' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white'}`}
          >g</button
        >
      </div>
      <button
        type="submit"
        disabled={isPending}
        class="px-2 py-1 bg-bambu-green text-white text-xs rounded hover:bg-bambu-green/80 disabled:opacity-50"
        >{saveLabel}</button
      >
      <button
        type="button"
        onclick={onCancel}
        disabled={isPending}
        class="px-2 py-1 text-xs text-bambu-gray hover:text-white">{cancelLabel}</button
      >
    </form>{:else}<div class="flex items-center gap-2">
      <span class="text-lg font-semibold text-white">{value}</span>
      <span class="text-xs text-bambu-gray">{unit}</span>
      {#if displayG !== null && unit === 'days'}<span class="text-lg font-semibold text-white"
          >≈ {displayG}g</span
        >{/if}
      {#if unit === 'g' && dailyRateG !== null && dailyRateG > 0}<span class="text-lg font-semibold text-white"
          >≈ {Math.round(value / dailyRateG)}d</span
        >{/if}
      <button onclick={onEdit} class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
        ><Edit2 class="w-3 h-3" /></button
      >
    </div>{/if}
</div>
