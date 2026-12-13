<script lang="ts">
  import type { TFunction } from 'i18next';
  import { normalizeBulkCreate } from './inventoryData';
  import { showToast } from '../../toast.svelte';
  import {
    api,
    type BuiltinFilament,
    type ColorCatalogEntry,
    type InventorySpool,
    type LocalPreset,
    type SlicerSetting,
    type SpoolCatalogEntry,
  } from '../../../api/client';
  import { getSwatchStyle } from '../../../utils/colors';
  import FilamentSection from './FilamentSection.svelte';
  import ColorSection from './ColorSection.svelte';
  import AdditionalSection from './AdditionalSection.svelte';
  import PAProfileSection from './PAProfileSection.svelte';
  import {
    type ColorPreset,
    type PrinterWithCalibrations,
    type SpoolFormData,
    defaultFormData,
    validateForm,
  } from '../../../components/spool-form/types';
  import {
    buildFilamentOptions,
    extractBrandsFromPresets,
    findPresetOption,
    loadRecentColors,
    parsePresetName,
    saveRecentColor,
  } from '../../../components/spool-form/utils';
  import { MATERIALS } from '../../../components/spool-form/constants';
  import { createQuery } from './query.svelte';

  import { styles } from './styles';
  import { untrack, onMount } from 'svelte';
  import {
    SIMPLE_COMMON_MATERIALS,
    type NewSpoolSubTab,
    type NewSpoolViewMode,
  } from './SpoolBuddyWriteTagPageTypes';

  let {
    currencySymbol,
    onCreated,
    selectedSpool,
    spoolmanMode,
    t,
  }: {
    currencySymbol: string;
    onCreated: (spool: InventorySpool, createdInSpoolman: boolean) => void;
    selectedSpool: InventorySpool | null;
    spoolmanMode: boolean;
    t: TFunction;
  } = $props();
  // Read inventory + settings from the shared query cache to drive the
  // category autocomplete and low-stock-threshold placeholder. #729
  // Spoolman-mode branched: see comment on the parent page's spools query.
  const allSpoolsForFormQuery = createQuery(() => ({
    queryKey: [spoolmanMode ? 'spoolman-inventory-spools' : 'inventory-spools', 'write-tag-form'],
    queryFn: () => (spoolmanMode ? api.getSpoolmanInventorySpools(true) : api.getSpools(true)),
  }));
  const { data: allSpoolsForForm = [] } = $derived(allSpoolsForFormQuery.current);
  const settingsForFormQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settingsForForm } = $derived(settingsForFormQuery.current);
  let viewMode = $state.raw<NewSpoolViewMode>('simple');
  let activeSubTab = $state.raw<NewSpoolSubTab>('filament');
  let formData = $state.raw<SpoolFormData>(untrack(() => defaultFormData));
  let errors = $state.raw<Partial<Record<keyof SpoolFormData, string>>>({});
  let quickAdd = $state.raw(false);
  let quantity = $state.raw(1);
  let creating = $state.raw(false);
  let createError = $state.raw<string | null>(null);
  let cloudAuthenticated = $state.raw(false);
  let loadingCloudPresets = $state.raw(false);
  let cloudPresets = $state.raw<SlicerSetting[]>([]);
  let localPresets = $state.raw<LocalPreset[]>([]);
  let builtinFilaments = $state.raw<BuiltinFilament[]>([]);
  let spoolCatalog = $state.raw<SpoolCatalogEntry[]>([]);
  let colorCatalog = $state.raw<ColorCatalogEntry[]>([]);
  let presetInputValue = $state.raw('');
  let recentColors = $state.raw<ColorPreset[]>([]);
  let printersWithCalibrations = $state.raw<PrinterWithCalibrations[]>([]);
  let selectedProfiles = $state.raw<Set<string>>(new Set());
  let expandedPrinters = $state.raw<Set<string>>(new Set());
  onMount(() => {
    recentColors = loadRecentColors();
  });
  $effect(() => {
    void viewMode;
    return untrack(() => {
      // Ignore responses from a previous view.
      let cancelled = false;
      const fetchData = async () => {
        // Only load full data when in full view mode
        if (viewMode !== 'full') {
          return;
        }

        loadingCloudPresets = true;
        try {
          // Fetch Bambu + Orca in parallel; merge their filament lists into
          // ``cloudPresets`` because ``OrcaProfileMeta`` is structurally
          // identical to ``SlicerSetting`` (same fields, same semantics).
          // Same shape as SpoolFormModal — see that for the rationale.
          const [bambuResult, orcaResult] = await Promise.allSettled([
            (async () => {
              const status = await api.getCloudStatus();
              if (!status.is_authenticated) return { connected: false, presets: [] as SlicerSetting[] };
              const presets = await api.getFilamentPresets();
              return { connected: true, presets };
            })(),
            (async () => {
              const status = await api.orcaCloudStatus();
              if (!status.connected) return { connected: false, presets: [] as SlicerSetting[] };
              const list = await api.orcaCloudListProfiles();
              return { connected: true, presets: list.filament };
            })(),
          ]);
          if (cancelled) return;
          const bambuConnected = bambuResult.status === 'fulfilled' && bambuResult.value.connected;
          const orcaConnected = orcaResult.status === 'fulfilled' && orcaResult.value.connected;
          const bambuPresets = bambuResult.status === 'fulfilled' ? bambuResult.value.presets : [];
          const orcaPresets = orcaResult.status === 'fulfilled' ? orcaResult.value.presets : [];
          cloudAuthenticated = bambuConnected || orcaConnected;
          cloudPresets = [...bambuPresets, ...orcaPresets];
        } catch {
          if (!cancelled) cloudAuthenticated = false;
        } finally {
          if (!cancelled) loadingCloudPresets = false;
        }

        api
          .getSpoolCatalog()
          .then((d) => {
            if (!cancelled) spoolCatalog = d;
          })
          .catch(() => undefined);
        api
          .getColorCatalog()
          .then((d) => {
            if (!cancelled) colorCatalog = d;
          })
          .catch(() => undefined);
        api
          .getLocalPresets()
          .then((r) => {
            if (!cancelled) localPresets = r.filament;
          })
          .catch(() => undefined);
        api
          .getBuiltinFilaments()
          .then((d) => {
            if (!cancelled) builtinFilaments = d;
          })
          .catch(() => undefined);

        try {
          const printers = await api.getPrinters();
          const statuses = await Promise.all(
            printers.map((p) => api.getPrinterStatus(p.id).catch(() => null)),
          );
          const results: PrinterWithCalibrations[] = [];
          for (let i = 0; i < printers.length; i++) {
            const printer = printers[i];
            const status = statuses[i];
            const connected = status?.connected ?? false;
            let calibrations: PrinterWithCalibrations['calibrations'] = [];
            if (connected) {
              try {
                const kRes = await api.getKProfiles(printer.id);
                calibrations = kRes.profiles.map((p) => ({
                  cali_idx: p.slot_id,
                  filament_id: p.filament_id,
                  setting_id: p.setting_id || '',
                  name: p.name,
                  k_value: parseFloat(p.k_value) || 0,
                  n_coef: parseFloat(p.n_coef) || 0,
                  extruder_id: p.extruder_id,
                  nozzle_diameter: p.nozzle_diameter,
                }));
              } catch {
                // ignore per-printer unsupported profile endpoints
              }
            }
            results.push({ printer: { ...printer, connected }, calibrations });
          }
          if (!cancelled) printersWithCalibrations = results;
        } catch {
          // ignore calibration loading errors on kiosk form
        }
      };

      fetchData();
      return () => {
        cancelled = true;
      };
    });
  });
  $effect(() => {
    if (printersWithCalibrations.length > 0) {
      expandedPrinters = new Set(printersWithCalibrations.map((p) => String(p.printer.id)));
    }
  });
  const filamentOptions = $derived.by(() =>
    buildFilamentOptions(cloudPresets, new Set(), localPresets, builtinFilaments),
  );
  const selectedPresetOption = $derived.by(() => findPresetOption(formData.slicer_filament, filamentOptions));
  const baseAvailableBrands = $derived.by(() => {
    const presetBrands = extractBrandsFromPresets(cloudPresets, localPresets);
    const catalogBrands = colorCatalog
      .map((entry) => entry.manufacturer?.trim())
      .filter((brand): brand is string => !!brand);
    return Array.from(new Set<string>([...presetBrands, ...catalogBrands])).sort((a, b) =>
      a.localeCompare(b),
    );
  });
  const baseAvailableMaterials = $derived.by(() => {
    const catalogMaterials = colorCatalog
      .map((entry) => entry.material?.trim())
      .filter((material): material is string => !!material);
    return Array.from(new Set<string>([...MATERIALS, ...catalogMaterials])).sort((a, b) =>
      a.localeCompare(b),
    );
  });
  const brandMaterialPairs = $derived.by(() => {
    const pairs: Array<{ brand: string; material: string }> = [];
    for (const entry of colorCatalog) {
      const brand = entry.manufacturer?.trim();
      const material = entry.material?.trim();
      if (brand && material) pairs.push({ brand, material });
    }
    for (const preset of cloudPresets) {
      const parsed = parsePresetName(preset.name);
      if (parsed.brand && parsed.material) pairs.push({ brand: parsed.brand, material: parsed.material });
    }
    for (const preset of localPresets) {
      const parsed = parsePresetName(preset.name);
      const brand = preset.filament_vendor?.trim() || parsed.brand;
      const material = parsed.material;
      if (brand && material) pairs.push({ brand, material });
    }
    return pairs;
  });
  const brandToMaterials = $derived.by(() => {
    const map = new Map<string, Set<string>>();
    for (const pair of brandMaterialPairs) {
      const brandKey = pair.brand.toLowerCase();
      const materialKey = pair.material.toLowerCase();
      if (!map.has(brandKey)) map.set(brandKey, new Set());
      map.get(brandKey)!.add(materialKey);
    }
    return map;
  });
  const materialToBrands = $derived.by(() => {
    const map = new Map<string, Set<string>>();
    for (const pair of brandMaterialPairs) {
      const brandKey = pair.brand.toLowerCase();
      const materialKey = pair.material.toLowerCase();
      if (!map.has(materialKey)) map.set(materialKey, new Set());
      map.get(materialKey)!.add(brandKey);
    }
    return map;
  });
  const availableBrands = $derived.by(() => {
    if (!formData.material) return baseAvailableBrands;
    const materialKey = formData.material.toLowerCase();
    const brandKeys = materialToBrands.get(materialKey);
    if (!brandKeys || brandKeys.size === 0) return baseAvailableBrands;
    return baseAvailableBrands.filter((brand) => brandKeys.has(brand.toLowerCase()));
  });
  const availableMaterials = $derived.by(() => {
    if (!formData.brand) return baseAvailableMaterials;
    const brandKey = formData.brand.toLowerCase();
    const materialKeys = brandToMaterials.get(brandKey);
    if (!materialKeys || materialKeys.size === 0) return baseAvailableMaterials;
    return baseAvailableMaterials.filter((material) => materialKeys.has(material.toLowerCase()));
  });
  const updateField = <K extends keyof SpoolFormData>(key: K, value: SpoolFormData[K]) => {
    formData = { ...formData, [key]: value };
    if (errors[key]) {
      errors = { ...errors, [key]: undefined };
    }
  };
  const handleColorUsed = (color: ColorPreset) => {
    recentColors = saveRecentColor(color, recentColors);
  };
  const saveKProfiles = async (spoolId: number) => {
    const save = spoolmanMode ? api.saveSpoolmanKProfiles : api.saveSpoolKProfiles;
    if (selectedProfiles.size === 0) {
      try {
        await save(spoolId, []);
      } catch {
        // ignore
      }
      return;
    }

    const profiles = [];
    for (const key of selectedProfiles) {
      const [printerIdStr, caliIdxStr, extruderStr] = key.split(':');
      const printerId = parseInt(printerIdStr);
      const caliIdx = parseInt(caliIdxStr);
      const extruder = extruderStr === 'null' ? 0 : parseInt(extruderStr);

      const pc = printersWithCalibrations.find((p) => p.printer.id === printerId);
      if (pc) {
        const cal = pc.calibrations.find((c) => c.cali_idx === caliIdx);
        if (cal) {
          profiles.push({
            printer_id: printerId,
            extruder,
            nozzle_diameter: cal.nozzle_diameter || '0.4',
            k_value: cal.k_value,
            name: cal.name || null,
            cali_idx: cal.cali_idx,
            setting_id: cal.setting_id || null,
          });
        }
      }
    }

    if (profiles.length > 0) {
      await save(spoolId, profiles);
    }
  };
  const handleCreate = async () => {
    createError = null;
    const validation = validateForm(formData, viewMode === 'simple' ? true : quickAdd);
    if (!validation.isValid) {
      errors = validation.errors;
      activeSubTab = 'filament';
      return;
    }

    const presetName = selectedPresetOption?.displayName || presetInputValue || null;
    const payload = {
      material: formData.material,
      subtype: formData.subtype || null,
      brand: formData.brand || null,
      color_name: formData.color_name || null,
      rgba: formData.rgba || null,
      extra_colors: formData.extra_colors || null,
      effect_type: formData.effect_type || null,
      label_weight: formData.label_weight,
      core_weight: formData.core_weight,
      core_weight_catalog_id: formData.core_weight_catalog_id,
      weight_used: formData.weight_used,
      slicer_filament: formData.slicer_filament || null,
      slicer_filament_name: presetName,
      nozzle_temp_min: null,
      nozzle_temp_max: null,
      note: formData.note || null,
      cost_per_kg: formData.cost_per_kg,
      added_full: null,
      last_used: null,
      encode_time: null,
      tag_uid: null,
      tray_uuid: null,
      data_origin: null,
      tag_type: null,
      last_scale_weight: null,
      last_weighed_at: null,
      category: formData.category.trim() || null,
      low_stock_threshold_pct: formData.low_stock_threshold_pct,
    };

    const createdInSpoolman = spoolmanMode;
    creating = true;
    try {
      const raw = quantity > 1
        ? spoolmanMode
          ? await api.bulkCreateSpoolmanInventorySpools(payload, quantity)
          : await api.bulkCreateSpools(payload, quantity)
        : [spoolmanMode ? await api.createSpoolmanInventorySpool(payload) : await api.createSpool(payload)];
      const { created, failed, requested } = normalizeBulkCreate(raw);
      if (failed || !created.length) {
        const message = t('inventory.spoolsPartiallyCreated', { created: created.length, total: requested || quantity });
        if (!created.length) {
          createError = message;
          return;
        }
        showToast(message, 'warning');
      }
      let profileFailed = false;
      for (const spool of created) {
        try {
          await saveKProfiles(spool.id);
        } catch {
          profileFailed = true;
        }
      }
      if (profileFailed) showToast(t('inventory.kProfileSaveFailed'), 'warning');
      onCreated(created[0], createdInSpoolman);
    } catch {
      createError = t('spoolbuddy.writeTag.createFailed', 'Failed to create spool');
    } finally {
      creating = false;
    }
  };
  const simpleColorHex = $derived(`#${(formData.rgba || '808080FF').slice(0, 6)}`);
  function setQuantity(value: typeof quantity) {
    quantity = value;
  }
  function setPresetInputValue(value: typeof presetInputValue) {
    presetInputValue = value;
  }
  function setSelectedProfiles(
    value: typeof selectedProfiles | ((prev: typeof selectedProfiles) => typeof selectedProfiles),
  ) {
    selectedProfiles = typeof value === 'function' ? value(selectedProfiles) : value;
  }
  function setExpandedPrinters(
    value: typeof expandedPrinters | ((prev: typeof expandedPrinters) => typeof expandedPrinters),
  ) {
    expandedPrinters = typeof value === 'function' ? value(expandedPrinters) : value;
  }
</script>

<div class="p-3 space-y-3 overflow-y-auto h-full">
  <div
    class="flex items-center justify-between px-2 py-2 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary"
  >
    <span class="text-sm text-zinc-200">{t('spoolbuddy.writeTag.viewMode', 'View')}</span>
    <div class="flex rounded-lg overflow-hidden border border-bambu-dark-tertiary">
      <button
        type="button"
        onclick={() => (viewMode = 'simple')}
        class={`px-3 py-1.5 text-xs font-medium ${
          viewMode === 'simple' ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark text-zinc-400'
        }`}
      >
        {t('spoolbuddy.writeTag.simpleView', 'Simple')}
      </button>
      <button
        type="button"
        onclick={() => (viewMode = 'full')}
        class={`px-3 py-1.5 text-xs font-medium ${
          viewMode === 'full' ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark text-zinc-400'
        }`}
      >
        {t('spoolbuddy.writeTag.fullView', 'Full')}
      </button>
    </div>
  </div>
  {#if viewMode === 'simple'}{#if selectedSpool}<div
        class="flex flex-col items-center justify-center h-full p-6 text-center bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
      >
        <div
          class="w-12 h-12 rounded-full mb-4 border border-white/10"
          use:styles={selectedSpool.rgba ? getSwatchStyle(selectedSpool.rgba) : { backgroundColor: '#666' }}
        ></div>
        <p class="text-white font-medium">
          {selectedSpool.brand ? `${selectedSpool.brand} ` : ''}{selectedSpool.material}
        </p>
        {#if selectedSpool.color_name}<p class="text-zinc-400 text-sm">{selectedSpool.color_name}</p>{/if}
        <p class="text-zinc-500 text-xs mt-1">{selectedSpool.label_weight}g</p>
        <p class="text-bambu-green text-sm mt-4">
          {t('spoolbuddy.writeTag.spoolCreated', 'Spool created! Ready to write.')}
        </p>
      </div>{:else}<div
        class="p-4 space-y-4 overflow-y-auto bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
      >
        <div>
          <label for="spoolbuddy.writeTag.material" class="block text-xs text-zinc-400 mb-1"
            >{t('spoolbuddy.writeTag.material', 'Material')}</label
          >
          <select
            id="spoolbuddy.writeTag.material"
            value={formData.material}
            onchange={(e) => updateField('material', e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-sm text-white focus:outline-none focus:border-bambu-green"
          >
            {#each SIMPLE_COMMON_MATERIALS as m (m)}
              <option value={m}>{m}</option>
            {/each}
          </select>
        </div>
        <div class="flex gap-3">
          <div class="flex-1">
            <label for="spoolbuddy.writeTag.colorName" class="block text-xs text-zinc-400 mb-1"
              >{t('spoolbuddy.writeTag.colorName', 'Color Name')}</label
            >
            <input
              id="spoolbuddy.writeTag.colorName"
              type="text"
              value={formData.color_name}
              oninput={(e) => updateField('color_name', e.currentTarget.value)}
              placeholder="Jade White"
              class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-sm text-white placeholder-zinc-500 focus:outline-none focus:border-bambu-green"
            />
          </div>
          <div>
            <label for="spoolbuddy.writeTag.color" class="block text-xs text-zinc-400 mb-1"
              >{t('spoolbuddy.writeTag.color', 'Color')}</label
            >
            <input
              id="spoolbuddy.writeTag.color"
              type="color"
              value={simpleColorHex}
              oninput={(e) =>
                updateField('rgba', e.currentTarget.value.replace('#', '').toUpperCase() + 'FF')}
              class="w-10 h-9 bg-transparent border border-bambu-dark-tertiary rounded cursor-pointer"
            />
          </div>
        </div>
        <div>
          <label for="spoolbuddy.writeTag.brand" class="block text-xs text-zinc-400 mb-1"
            >{t('spoolbuddy.writeTag.brand', 'Brand')}</label
          >
          <input
            id="spoolbuddy.writeTag.brand"
            type="text"
            value={formData.brand}
            oninput={(e) => updateField('brand', e.currentTarget.value)}
            placeholder="Polymaker"
            class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-sm text-white placeholder-zinc-500 focus:outline-none focus:border-bambu-green"
          />
        </div>
        <div>
          <label for="spoolbuddy.writeTag.weight" class="block text-xs text-zinc-400 mb-1"
            >{t('spoolbuddy.writeTag.weight', 'Weight (g)')}</label
          >
          <input
            id="spoolbuddy.writeTag.weight"
            type="number"
            value={formData.label_weight}
            oninput={(e) => updateField('label_weight', parseInt(e.currentTarget.value) || 0)}
            min={0}
            max={10000}
            class="w-full px-3 py-2 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-sm text-white focus:outline-none focus:border-bambu-green"
          />
        </div>
        <button
          onclick={handleCreate}
          disabled={creating || !formData.material}
          class="w-full py-2.5 bg-bambu-green hover:bg-bambu-green/80 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium rounded transition-colors"
        >
          {creating
            ? t('spoolbuddy.writeTag.creating', 'Creating...')
            : t('spoolbuddy.writeTag.createSpool', 'Create Spool')}
        </button>
      </div>{/if}{:else}
    <div
      class="flex items-center justify-between px-2 py-2 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary"
    >
      <span class="text-sm text-zinc-200">{t('inventory.quickAdd', 'Quick Add')}</span>
      <button
        type="button"
        role="switch"
        aria-checked={quickAdd}
        aria-label={t('inventory.quickAdd', 'Quick Add')}
        onclick={() => (quickAdd = !quickAdd)}
        class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors ${
          quickAdd ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
        }`}
      >
        <span
          class={`inline-block h-4.5 w-4.5 rounded-full bg-white transition-transform ${quickAdd ? 'translate-x-6' : 'translate-x-1'}`}
        ></span>
      </button>
    </div>
    <div class="flex border border-bambu-dark-tertiary rounded-lg overflow-hidden">
      <button
        onclick={() => (activeSubTab = 'filament')}
        class={`flex-1 py-2.5 text-sm font-medium ${
          activeSubTab === 'filament'
            ? 'bg-bambu-green/15 text-bambu-green'
            : 'bg-bambu-dark-secondary text-zinc-400'
        }`}
      >
        {t('inventory.filamentInfoTab', 'Filament')}
      </button>
      {#if !quickAdd}<button
          onclick={() => (activeSubTab = 'pa-profile')}
          class={`flex-1 py-2.5 text-sm font-medium ${
            activeSubTab === 'pa-profile'
              ? 'bg-bambu-green/15 text-bambu-green'
              : 'bg-bambu-dark-secondary text-zinc-400'
          }`}
        >
          {t('inventory.paProfileTab', 'PA Profile')}
        </button>{/if}
    </div>
    <div class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg p-3">
      {#if activeSubTab === 'filament'}<div class="space-y-4">
          <FilamentSection
            {formData}
            {updateField}
            {cloudAuthenticated}
            {loadingCloudPresets}
            {presetInputValue}
            {setPresetInputValue}
            {selectedPresetOption}
            {filamentOptions}
            {availableBrands}
            {availableMaterials}
            {quickAdd}
            {quantity}
            onQuantityChange={setQuantity}
            {errors}
          />
          <ColorSection
            {formData}
            {updateField}
            {recentColors}
            onColorUsed={handleColorUsed}
            catalogColors={colorCatalog}
          />
          <AdditionalSection
            {formData}
            {updateField}
            {spoolCatalog}
            {currencySymbol}
            availableCategories={Array.from(
              new Set(allSpoolsForForm.map((s) => s.category?.trim()).filter((c): c is string => !!c)),
            ).sort((a, b) => a.localeCompare(b))}
            globalLowStockThreshold={settingsForForm?.low_stock_threshold ?? 20}
          />
        </div>{:else}<PAProfileSection
          {formData}
          {updateField}
          {printersWithCalibrations}
          {selectedProfiles}
          {setSelectedProfiles}
          {expandedPrinters}
          {setExpandedPrinters}
        />{/if}
    </div>
  {/if}
  {#if createError}<div
      class="text-sm text-red-400 bg-red-900/20 border border-red-900/40 rounded-lg px-3 py-2"
    >
      {createError}
    </div>{/if}
  {#if viewMode === 'full'}<button
      onclick={handleCreate}
      disabled={creating}
      class="w-full py-3 bg-bambu-green hover:bg-bambu-green/80 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium rounded transition-colors"
    >
      {creating
        ? t('spoolbuddy.writeTag.creating', 'Creating...')
        : t('spoolbuddy.writeTag.createSpool', 'Create Spool')}
    </button>{/if}
  {#if viewMode === 'full' && selectedSpool}<div
      class="flex flex-col items-center justify-center p-4 text-center bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
    >
      <div
        class="w-12 h-12 rounded-full mb-4 border border-white/10"
        use:styles={selectedSpool.rgba ? getSwatchStyle(selectedSpool.rgba) : { backgroundColor: '#666' }}
      ></div>
      <p class="text-white font-medium">
        {selectedSpool.brand ? `${selectedSpool.brand} ` : ''}{selectedSpool.material}
      </p>
      {#if selectedSpool.color_name}<p class="text-zinc-400 text-sm">{selectedSpool.color_name}</p>{/if}
      <p class="text-zinc-500 text-xs mt-1">{selectedSpool.label_weight}g</p>
      <p class="text-bambu-green text-sm mt-4">
        {t('spoolbuddy.writeTag.spoolCreated', 'Spool created! Ready to write.')}
      </p>
    </div>{/if}
</div>
