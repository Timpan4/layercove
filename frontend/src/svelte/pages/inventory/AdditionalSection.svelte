<script lang="ts">
  import { type AdditionalSectionProps } from '../../../components/spool-form/types';
  import SpoolWeightPicker from './SpoolWeightPicker.svelte';
  import { showToast } from '../../toast.svelte';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  let {
    formData,
    updateField,
    spoolCatalog,
    currencySymbol,
    availableCategories,
    availableLocations = [],
    onCreateLocation,
    globalLowStockThreshold,
    spoolmanMode = false,
  }: AdditionalSectionProps = $props();
  const t = $derived($translations);
  let measuredInput = $state.raw('');
  let isMeasuredFocused = $state.raw(false);
  let remainingInput = $state.raw('');
  let isRemainingFocused = $state.raw(false);
  let newLocationName = $state.raw('');
  let creatingLocation = $state.raw(false);
  const remainingWeight = $derived(Math.max(0, formData.label_weight - formData.weight_used));
  const measuredDefault = $derived(formData.core_weight + remainingWeight);
  $effect(() => {
    if (!isMeasuredFocused) {
      measuredInput = String(measuredDefault);
    }
  });
  $effect(() => {
    if (!isRemainingFocused) {
      remainingInput = String(remainingWeight);
    }
  });
</script>

<div class="space-y-4">
  {#if spoolmanMode}<p class="text-xs text-bambu-gray px-1">
      {t('inventory.spoolWeightManagedBySpoolman')}
    </p>{:else}<SpoolWeightPicker
      catalog={spoolCatalog}
      value={formData.core_weight}
      onChange={(weight) => updateField('core_weight', weight)}
      catalogId={formData.core_weight_catalog_id}
      onCatalogIdChange={(id) => updateField('core_weight_catalog_id', id)}
    />{/if}

  <div>
    <label for="spool-remaining-weight" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.currentWeight')}</label
    >
    <div class="flex items-center gap-2">
      <div class="relative flex-1">
        <input
          id="spool-remaining-weight"
          type="number"
          value={remainingInput}
          min={0}
          max={formData.label_weight}
          onfocus={() => (isRemainingFocused = true)}
          oninput={(e) => {
            remainingInput = e.currentTarget.value;
          }}
          onblur={() => {
            isRemainingFocused = false;
            const raw = remainingInput.trim();
            const remaining = Number(raw);
            if (!raw || !Number.isFinite(remaining) || remaining < 0 || remaining > formData.label_weight) {
              remainingInput = String(remainingWeight);
              return;
            }
            const rounded = Math.round(remaining);
            updateField('weight_used', Math.max(0, formData.label_weight - rounded));
            remainingInput = String(rounded);
          }}
          class="w-full px-3 py-2 pr-7 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        />
        <span class="absolute right-2 top-1/2 -translate-y-1/2 text-xs text-bambu-gray">g</span>
      </div>
      <span class="text-xs text-bambu-gray shrink-0">/ {formData.label_weight}g</span>
    </div>
  </div>

  <div>
    <label for="spool-measured-weight" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.measuredWeight')}</label
    >
    <div class="flex items-center gap-2">
      <div class="relative flex-1">
        <input
          id="spool-measured-weight"
          type="number"
          value={measuredInput}
          min={0}
          onfocus={() => (isMeasuredFocused = true)}
          oninput={(e) => {
            measuredInput = e.currentTarget.value;
          }}
          onblur={() => {
            isMeasuredFocused = false;
            const raw = measuredInput.trim();
            const measured = Number(raw);
            const minAllowed = formData.core_weight;
            const maxAllowed = formData.core_weight + formData.label_weight;

            if (!raw || !Number.isFinite(measured) || measured < minAllowed || measured > maxAllowed) {
              showToast(t('inventory.measuredWeightError', { min: minAllowed, max: maxAllowed }), 'error');
              measuredInput = String(measuredDefault);
              return;
            }

            const rounded = Math.round(measured);
            const remaining = Math.max(0, Math.min(formData.label_weight, rounded - formData.core_weight));
            updateField('weight_used', Math.max(0, formData.label_weight - remaining));
            measuredInput = String(rounded);
          }}
          class="w-full px-3 py-2 pr-7 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        />
        <span class="absolute right-2 top-1/2 -translate-y-1/2 text-xs text-bambu-gray">g</span>
      </div>
      <span class="text-xs text-bambu-gray shrink-0">/ {formData.core_weight + formData.label_weight}g</span>
    </div>
  </div>

  <div>
    <label for="spool-cost" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.costPerKg', 'Cost per kg')}</label
    >
    <div class="flex items-center gap-2">
      <div class="relative flex-1">
        <span class="absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray text-sm pointer-events-none"
          >{currencySymbol}</span
        >
        <input
          id="spool-cost"
          type="number"
          value={formData.cost_per_kg ?? ''}
          min={0}
          step={0.01}
          placeholder="0.00"
          oninput={(e) => {
            const value = e.currentTarget.value === '' ? null : parseFloat(e.currentTarget.value);
            updateField('cost_per_kg', value);
          }}
          use:styles={{ paddingLeft: `${Math.max(2, currencySymbol.length * 0.6 + 1)}rem` }}
          class="w-full py-2 pr-3 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        />
      </div>
    </div>
  </div>

  <div>
    <label class="block text-sm font-medium text-bambu-gray mb-1" for="spool-category">
      {t('inventory.category')}
    </label>
    <input
      id="spool-category"
      type="text"
      list="spool-category-options"
      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
      placeholder={t('inventory.categoryPlaceholder')}
      value={formData.category}
      maxlength={50}
      oninput={(e) => updateField('category', e.currentTarget.value)}
    />
    {#if availableCategories.length > 0}<datalist id="spool-category-options">
        {#each availableCategories as c (c)}
          <option value={c}></option>
        {/each}
      </datalist>{/if}
  </div>

  <div>
    <label class="block text-sm font-medium text-bambu-gray mb-1" for="spool-low-stock-threshold">
      {t('inventory.lowStockThresholdOverride')}
    </label>
    <div class="flex items-center gap-2">
      <div class="relative flex-1">
        <input
          id="spool-low-stock-threshold"
          type="number"
          class="w-full px-3 py-2 pr-8 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
          placeholder={String(globalLowStockThreshold)}
          value={formData.low_stock_threshold_pct ?? ''}
          min={1}
          max={99}
          step={1}
          oninput={(e) => {
            const raw = e.currentTarget.value;
            if (raw === '') {
              updateField('low_stock_threshold_pct', null);
              return;
            }
            const n = Number(raw);
            if (Number.isFinite(n)) {
              updateField('low_stock_threshold_pct', Math.min(99, Math.max(1, Math.round(n))));
            }
          }}
        />
        <span class="absolute right-3 top-1/2 -translate-y-1/2 text-xs text-bambu-gray pointer-events-none"
          >%</span
        >
      </div>
    </div>
    <p class="text-xs text-bambu-gray mt-1">
      {t('inventory.lowStockThresholdOverrideHelp', { global: globalLowStockThreshold })}
    </p>
  </div>

  <div>
    <label for="spool-note" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.note')}</label
    >
    <textarea
      id="spool-note"
      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green resize-none min-h-[80px]"
      placeholder={t('inventory.notePlaceholder')}
      value={formData.note}
      oninput={(e) => updateField('note', e.currentTarget.value)}
    ></textarea>
  </div>

  <div>
    <label class="block text-sm font-medium text-bambu-gray mb-1" for="spool-storage-location">
      {t('inventory.storageLocation')}
    </label>
    <select
      id="spool-storage-location"
      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
      value={formData.location_id ?? ''}
      onchange={(e) => {
        const raw = e.currentTarget.value;
        if (!raw) {
          updateField('location_id', null);
          return;
        }
        const id = Number(raw);
        updateField('location_id', id);
      }}
    >
      <option value="">{t('inventory.storageLocationNone')}</option>
      {#each availableLocations as loc (loc.id)}
        <option value={loc.id}>{loc.name}</option>
      {/each}
    </select>
    {#if onCreateLocation}<div class="mt-2 flex gap-2">
        <input
          type="text"
          maxlength={255}
          class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
          aria-label={t('locations.createPlaceholder')}
          placeholder={t('locations.createPlaceholder')}
          value={newLocationName}
          oninput={(e) => (newLocationName = e.currentTarget.value)}
        />
        <button
          type="button"
          class="px-3 py-2 text-sm rounded-lg bg-bambu-dark-tertiary text-white hover:bg-bambu-gray-dark disabled:opacity-50"
          disabled={!newLocationName.trim() || creatingLocation}
          onclick={async () => {
            const trimmed = newLocationName.trim();
            if (!trimmed || !onCreateLocation) return;
            creatingLocation = true;
            try {
              const created = await onCreateLocation(trimmed);
              if (created) {
                updateField('location_id', created.id);
                newLocationName = '';
              }
            } finally {
              creatingLocation = false;
            }
          }}
        >
          {t('locations.addShort')}
        </button>
      </div>{/if}
  </div>
</div>
