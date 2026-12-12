<script lang="ts">
  import { Search, Loader2, ChevronDown, Cloud, CloudOff } from '@lucide/svelte';
  import { type FilamentSectionProps, type FilamentOption } from '../../../components/spool-form/types';
  import { KNOWN_VARIANTS } from '../../../components/spool-form/constants';
  import { parsePresetName } from '../../../components/spool-form/utils';
  import { untrack, onMount } from 'svelte';
  import { t as translations } from '../../i18n';

  let {
    formData,
    updateField,
    cloudAuthenticated,
    loadingCloudPresets,
    presetInputValue,
    setPresetInputValue,
    selectedPresetOption,
    filamentOptions,
    availableBrands,
    availableMaterials,
    quickAdd,
    quantity,
    onQuantityChange,
    errors,
  }: FilamentSectionProps = $props();
  const t = $derived($translations);
  let presetDropdownOpen = $state.raw(false);
  let brandDropdownOpen = $state.raw(false);
  let subtypeDropdownOpen = $state.raw(false);
  let materialDropdownOpen = $state.raw(false);
  let brandSearch = $state.raw('');
  let subtypeSearch = $state.raw('');
  let materialSearch = $state.raw('');
  let labelInput = $state.raw(untrack(() => String(formData.label_weight)));
  let isLabelFocused = $state.raw(false);
  let presetRef = $state.raw<HTMLDivElement | null>(null);
  let brandRef = $state.raw<HTMLDivElement | null>(null);
  let subtypeRef = $state.raw<HTMLDivElement | null>(null);
  let materialRef = $state.raw<HTMLDivElement | null>(null);
  // Close dropdowns on outside click
  onMount(() => {
    const handleClick = (e: MouseEvent) => {
      if (presetRef && !presetRef.contains(e.target as Node)) {
        presetDropdownOpen = false;
      }
      if (materialRef && !materialRef.contains(e.target as Node)) {
        materialDropdownOpen = false;
      }
      if (brandRef && !brandRef.contains(e.target as Node)) {
        brandDropdownOpen = false;
      }
      if (subtypeRef && !subtypeRef.contains(e.target as Node)) {
        subtypeDropdownOpen = false;
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  });
  // Filtered presets based on search
  const filteredPresets = $derived.by(() => {
    if (!presetInputValue) return filamentOptions;
    const search = presetInputValue.toLowerCase();
    return filamentOptions.filter(
      (o) => o.displayName.toLowerCase().includes(search) || o.code.toLowerCase().includes(search),
    );
  });
  // Filtered brands
  const filteredBrands = $derived.by(() => {
    if (!brandSearch) return availableBrands;
    const search = brandSearch.toLowerCase();
    const filtered = availableBrands.filter((b) => b.toLowerCase().includes(search));
    // Sort: exact match first, then others
    return filtered.sort((a, b) => {
      const aExact = a.toLowerCase() === search;
      const bExact = b.toLowerCase() === search;
      if (aExact && !bExact) return -1;
      if (!aExact && bExact) return 1;
      return a.localeCompare(b);
    });
  });
  const filteredVariants = $derived.by(() => {
    if (!subtypeSearch) return KNOWN_VARIANTS;
    const search = subtypeSearch.toLowerCase();
    return KNOWN_VARIANTS.filter((v) => v.toLowerCase().includes(search));
  });
  const filteredMaterials = $derived.by(() => {
    if (!materialSearch) return availableMaterials;
    const search = materialSearch.toLowerCase();
    const filtered = availableMaterials.filter((m) => m.toLowerCase().includes(search));
    // Sort: exact match first, then others
    return filtered.sort((a, b) => {
      const aExact = a.toLowerCase() === search;
      const bExact = b.toLowerCase() === search;
      if (aExact && !bExact) return -1;
      if (!aExact && bExact) return 1;
      return a.localeCompare(b);
    });
  });
  $effect(() => {
    if (!isLabelFocused) {
      labelInput = String(formData.label_weight);
    }
  });
  // Handle preset selection
  const handlePresetSelect = (option: FilamentOption) => {
    updateField('slicer_filament', option.code);
    setPresetInputValue(option.displayName);
    presetDropdownOpen = false;

    // Auto-fill material, brand, subtype from preset name
    const parsed = parsePresetName(option.name);
    if (parsed.material) updateField('material', parsed.material);
    if (parsed.brand) updateField('brand', parsed.brand);
    if (parsed.variant) updateField('subtype', parsed.variant);
  };
</script>

<div class="space-y-4">
  {#if !quickAdd}<div class="flex items-center gap-2 text-xs text-bambu-gray">
      {#if loadingCloudPresets}<Loader2 class="w-3 h-3 animate-spin" />
        {t('inventory.loadingPresets')}{:else if cloudAuthenticated}<Cloud class="w-3 h-3 text-bambu-green" />
        {t('inventory.cloudConnected')}{:else}<CloudOff class="w-3 h-3" />
        {t('inventory.cloudNotConnected')}{/if}
    </div>{/if}

  {#if !quickAdd}<div>
      <label for="spool-preset" class="block text-sm font-medium text-bambu-gray mb-1">
        {t('inventory.slicerPreset')} *
      </label>
      <div class="relative" bind:this={presetRef}>
        <Search
          class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none"
        />
        <input
          id="spool-preset"
          type="text"
          class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
          placeholder={t('inventory.searchPresets')}
          value={presetInputValue}
          oninput={(e) => {
            setPresetInputValue(e.currentTarget.value);
            presetDropdownOpen = true;
          }}
          onfocus={() => {
            presetDropdownOpen = true;
            setPresetInputValue('');
          }}
        />
        {#if presetDropdownOpen}<div
            class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-64 overflow-y-auto"
          >
            {#if filteredPresets.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
                {t('inventory.noPresetsFound')}
              </div>{:else}{#each filteredPresets as option (`${option.code}::${option.name}`)}
                <button
                  type="button"
                  class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary truncate ${
                    selectedPresetOption?.code === option.code
                      ? 'bg-bambu-green/10 text-bambu-green'
                      : 'text-white'
                  }`}
                  onclick={() => handlePresetSelect(option)}
                >
                  {option.displayName}
                </button>
              {/each}{/if}
          </div>{/if}
      </div>
      {#if selectedPresetOption}<div class="mt-1 text-xs text-bambu-gray">
          {t('inventory.selectedPreset')}:
          <span class="font-mono text-bambu-green">{selectedPresetOption.code}</span>
        </div>{/if}
      {#if errors?.slicer_filament}<p class="mt-1 text-xs text-red-700 dark:text-red-400">
          {errors.slicer_filament}
        </p>{/if}
    </div>{/if}

  <div>
    <label for="spool-material" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.material')} *</label
    >
    <div class="relative" bind:this={materialRef}>
      <input
        id="spool-material"
        type="text"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
        placeholder={t('inventory.selectMaterial')}
        value={materialDropdownOpen ? materialSearch : formData.material}
        oninput={(e) => {
          materialSearch = e.currentTarget.value;
          materialDropdownOpen = true;
        }}
        onfocus={() => {
          materialDropdownOpen = true;
          materialSearch = '';
        }}
      />
      <ChevronDown
        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none"
      />
      {#if materialDropdownOpen}<div
          class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
        >
          {#if filteredMaterials.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
              {t('inventory.noResults')}
            </div>{:else}{#each filteredMaterials as material (material)}
              <button
                type="button"
                class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                  formData.material === material ? 'bg-bambu-green/10 text-bambu-green' : 'text-white'
                }`}
                onclick={() => {
                  updateField('material', material);
                  materialDropdownOpen = false;
                  materialSearch = '';
                }}
              >
                {material}
              </button>
            {/each}{/if}

          {#if materialSearch && !filteredMaterials.includes(materialSearch)}<button
              type="button"
              class="w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary text-bambu-green border-t border-bambu-dark-tertiary"
              onclick={() => {
                updateField('material', materialSearch);
                materialDropdownOpen = false;
                materialSearch = '';
              }}
            >
              {t('inventory.useCustomMaterial', { material: materialSearch })}
            </button>{/if}
        </div>{/if}
    </div>
    {#if errors?.material}<p class="mt-1 text-xs text-red-700 dark:text-red-400">{errors.material}</p>{/if}
  </div>

  <div>
    <label for="spool-brand" class="block text-sm font-medium text-bambu-gray mb-1">
      {t('inventory.brand')}{#if !quickAdd}{' *'}{/if}
    </label>
    <div class="relative" bind:this={brandRef}>
      <input
        id="spool-brand"
        type="text"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
        placeholder={t('inventory.searchBrand')}
        value={brandDropdownOpen ? brandSearch : formData.brand}
        oninput={(e) => {
          brandSearch = e.currentTarget.value;
          brandDropdownOpen = true;
        }}
        onfocus={() => {
          brandDropdownOpen = true;
          brandSearch = '';
        }}
      />
      <ChevronDown
        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none"
      />
      {#if brandDropdownOpen}<div
          class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
        >
          {#if filteredBrands.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
              {t('inventory.noResults')}
            </div>{:else}{#each filteredBrands as brand (brand)}
              <button
                type="button"
                class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                  formData.brand === brand ? 'bg-bambu-green/10 text-bambu-green' : 'text-white'
                }`}
                onclick={() => {
                  updateField('brand', brand);
                  brandDropdownOpen = false;
                  brandSearch = '';
                }}
              >
                {brand}
              </button>
            {/each}{/if}

          {#if brandSearch && !filteredBrands.includes(brandSearch)}<button
              type="button"
              class="w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary text-bambu-green border-t border-bambu-dark-tertiary"
              onclick={() => {
                updateField('brand', brandSearch);
                brandDropdownOpen = false;
                brandSearch = '';
              }}
            >
              {t('inventory.useCustomBrand', { brand: brandSearch })}
            </button>{/if}
        </div>{/if}
    </div>
    {#if errors?.brand}<p class="mt-1 text-xs text-red-700 dark:text-red-400">{errors.brand}</p>{/if}
  </div>

  <div>
    <label for="spool-subtype" class="block text-sm font-medium text-bambu-gray mb-1">
      {t('inventory.subtype')}{#if !quickAdd}{' *'}{/if}
    </label>
    <div class="relative" bind:this={subtypeRef}>
      <input
        id="spool-subtype"
        type="text"
        value={subtypeDropdownOpen ? subtypeSearch : formData.subtype}
        oninput={(e) => {
          subtypeSearch = e.currentTarget.value;
          subtypeDropdownOpen = true;
        }}
        onfocus={() => {
          subtypeDropdownOpen = true;
          subtypeSearch = '';
        }}
        placeholder="Basic, Matte, Silk..."
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
      />
      <ChevronDown
        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none"
      />
      {#if subtypeDropdownOpen}<div
          class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-48 overflow-y-auto"
        >
          {#if filteredVariants.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
              {t('inventory.noResults')}
            </div>{:else}{#each filteredVariants as variant (variant)}
              <button
                type="button"
                class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
                  formData.subtype === variant ? 'bg-bambu-green/10 text-bambu-green' : 'text-white'
                }`}
                onclick={() => {
                  updateField('subtype', variant);
                  subtypeDropdownOpen = false;
                  subtypeSearch = '';
                }}
              >
                {variant}
              </button>
            {/each}{/if}
          {#if subtypeSearch && !KNOWN_VARIANTS.some((v) => v.toLowerCase() === subtypeSearch
                  .toLowerCase()
                  .trim())}<button
              type="button"
              class="w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary text-bambu-green border-t border-bambu-dark-tertiary"
              onclick={() => {
                updateField('subtype', subtypeSearch);
                subtypeDropdownOpen = false;
                subtypeSearch = '';
              }}
            >
              {t('inventory.useCustomBrand', { brand: subtypeSearch })}
            </button>{/if}
        </div>{/if}
    </div>
    {#if errors?.subtype}<p class="mt-1 text-xs text-red-700 dark:text-red-400">{errors.subtype}</p>{/if}
  </div>

  <div>
    <label for="spool-label-weight" class="block text-sm font-medium text-bambu-gray mb-1"
      >{t('inventory.labelWeight')}</label
    >
    <div class="relative">
      <input
        id="spool-label-weight"
        type="number"
        class="w-full px-3 py-2 pr-7 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        value={labelInput}
        min={0}
        onfocus={() => (isLabelFocused = true)}
        oninput={(e) => (labelInput = e.currentTarget.value)}
        onblur={() => {
          isLabelFocused = false;
          const raw = labelInput.trim();
          const next = Number(raw);
          if (!raw || !Number.isFinite(next) || next < 0) {
            labelInput = String(formData.label_weight);
            return;
          }
          const rounded = Math.round(next);
          updateField('label_weight', rounded);
          labelInput = String(rounded);
        }}
      />
      <span class="absolute right-2 top-1/2 -translate-y-1/2 text-xs text-bambu-gray">g</span>
    </div>
  </div>

  {#if quickAdd}<div>
      <label for="spool-quantity" class="block text-sm font-medium text-bambu-gray mb-1"
        >{t('inventory.quantity')}</label
      >
      <input
        id="spool-quantity"
        type="number"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        value={quantity}
        min={1}
        max={100}
        oninput={(e) => {
          const val = Math.max(1, Math.min(100, parseInt(e.currentTarget.value) || 1));
          onQuantityChange(val);
        }}
      />
    </div>{/if}
</div>
