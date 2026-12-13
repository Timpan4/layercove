<script lang="ts">
  import { dismissOutside } from './dialog';
  import { X, Loader2, Save, Beaker, Palette, Zap, Tag, Unlink } from '@lucide/svelte';
  import {
    api,
    ApiError,
    type SlicerSetting,
    type ColorCatalogEntry,
    type SpoolCatalogEntry,
    type LocalPreset,
    type BuiltinFilament,
    type SpoolKProfileInput,
    type SpoolmanFilamentEntry,
  } from '../../../api/client';
  import Button from '../../Button.svelte';
  import {
    type SpoolFormData,
    type PrinterWithCalibrations,
    type ColorPreset,
    defaultFormData,
    validateForm,
    SPOOLMAN_LINKED_FIELDS,
  } from '../../../components/spool-form/types';
  import {
    buildFilamentOptions,
    extractBrandsFromPresets,
    findPresetOption,
    loadQuickAddPreference,
    loadRecentColors,
    parsePresetName,
    saveQuickAddPreference,
    saveRecentColor,
  } from '../../../components/spool-form/utils';
  import { MATERIALS } from '../../../components/spool-form/constants';
  import FilamentSection from './FilamentSection.svelte';
  import ColorSection from './ColorSection.svelte';
  import AdditionalSection from './AdditionalSection.svelte';
  import SpoolmanFilamentPicker from './SpoolmanFilamentPicker.svelte';
  import PAProfileSection from './PAProfileSection.svelte';
  import SpoolUsageHistory from './SpoolUsageHistory.svelte';
  import {
    inventoryData,
    inventoryQueryKeys,
    invalidateInventory,
    invalidateInventoryAssignments,
    invalidateInventoryLocations,
    normalizeBulkCreate,
    type SpoolData,
  } from './inventoryData';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { showToast } from '../../toast.svelte';
  import { styles } from './styles';
  import { untrack, onMount } from 'svelte';
  import { t as translations } from '../../i18n';
  import { type TabId, CLEAR_TAG_PAYLOAD, type SpoolFormModalProps } from './SpoolFormModalTypes';

  let {
    isOpen,
    onClose,
    spool,
    mode,
    printersWithCalibrations = [],
    currencySymbol,
    onSpoolsCreated,
    source = 'local',
  }: SpoolFormModalProps = $props();
  const t = $derived($translations);
  const inventory = $derived(inventoryData(source));
  const spoolmanMode = $derived(source === 'spoolman');
  let dialogRef = $state.raw<HTMLDivElement | null>(null);
  const refreshSpoolQueries = () => invalidateInventory(queryClient, source);
  const isEditing = $derived(mode === 'edit');
  const isCopying = $derived(mode === 'copy');
  // Form state
  let formData = $state.raw<SpoolFormData>(untrack(() => defaultFormData));
  let errors = $state.raw<Partial<Record<keyof SpoolFormData, string>>>({});
  let activeTab = $state.raw<TabId>('filament');
  let weightTouched = $state.raw(false);
  let locationIdTouched = $state.raw(false);
  let quickAdd = $state.raw(loadQuickAddPreference());
  let quantity = $state.raw(1);
  // Cloud presets
  let cloudAuthenticated = $state.raw(false);
  let loadingCloudPresets = $state.raw(false);
  let cloudPresets = $state.raw<SlicerSetting[]>([]);
  let presetInputValue = $state.raw('');
  // Spool catalog
  let spoolCatalog = $state.raw<SpoolCatalogEntry[]>([]);
  let storageLocations = $state.raw<{ id: number; name: string }[]>([]);
  // Local presets (OrcaSlicer imports)
  let localPresets = $state.raw<LocalPreset[]>([]);
  // Built-in filaments (static fallback)
  let builtinFilaments = $state.raw<BuiltinFilament[]>([]);
  // Color catalog
  let colorCatalog = $state.raw<ColorCatalogEntry[]>([]);
  // Color state
  let recentColors = $state.raw<ColorPreset[]>([]);
  // PA Profile state
  let fetchedCalibrations = $state.raw<PrinterWithCalibrations[]>([]);
  let selectedProfiles = $state.raw<Set<string>>(new Set());
  let expandedPrinters = $state.raw<Set<string>>(new Set());
  // Use prop if provided, otherwise use self-fetched data
  const resolvedCalibrations = $derived(
    printersWithCalibrations.length > 0 ? printersWithCalibrations : fetchedCalibrations,
  );
  // Count selected PA profiles for tab badge
  const selectedProfileCount = $derived(selectedProfiles.size);
  // Fetch Spoolman filament catalog when in Spoolman mode
  // retry:false — Spoolman may be intentionally disabled (400); don't flood the server
  const spoolmanFilamentsQuery = createQuery<SpoolmanFilamentEntry[], Error>(() => ({
    queryKey: inventoryQueryKeys.spoolmanFilaments,
    queryFn: () => api.getSpoolmanInventoryFilaments(),
    enabled: inventory.supports.filamentCatalog && isOpen,
    staleTime: 60_000,
    retry: false,
  }));
  const {
    data: spoolmanFilaments = [],
    isLoading: isLoadingFilaments,
    error: filamentsError,
  } = $derived(spoolmanFilamentsQuery.current);
  // Load recent colors on mount
  onMount(() => {
    recentColors = loadRecentColors();
  });
  // Fetch cloud presets and catalog when modal opens. Fetches Bambu Cloud
  // and Orca Cloud in parallel; merges Orca filaments into ``cloudPresets``
  // since ``OrcaProfileMeta`` is structurally identical to ``SlicerSetting``
  // (same fields, same semantics). ``cloudAuthenticated`` flips on if either
  // cloud is connected — the UI only uses it to gate "no cloud" hints.
  $effect(() => {
    // Ignore responses from a previous editor session.
    let cancelled = false;
    if (isOpen) {
      const fetchData = async () => {
        loadingCloudPresets = true;
        try {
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
              // OrcaProfileMeta is structurally identical to SlicerSetting.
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
        } catch (e) {
          if (cancelled) return;
          console.error('Failed to fetch cloud presets:', e);
          cloudAuthenticated = false;
        } finally {
          if (!cancelled) loadingCloudPresets = false;
        }
      };
      fetchData();
      if (!spoolmanMode) {
        api
          .getSpoolCatalog()
          .then((data) => {
            if (!cancelled) spoolCatalog = data;
          })
          .catch(console.error);
      }
      api
        .getColorCatalog()
        .then((data) => {
          if (!cancelled) colorCatalog = data;
        })
        .catch(console.error);
      api
        .getLocalPresets()
        .then((r) => {
          if (!cancelled) localPresets = r.filament;
        })
        .catch(console.error);
      api
        .getBuiltinFilaments()
        .then((data) => {
          if (!cancelled) builtinFilaments = data;
        })
        .catch(console.error);
      api
        .getLocations()
        .then((locs) => {
          if (!cancelled) storageLocations = locs.map(({ id, name }) => ({ id, name }));
        })
        .catch(console.error);

      // Fetch printer calibrations if not provided via props
      if (printersWithCalibrations.length === 0) {
        (async () => {
          try {
            const printers = await api.getPrinters();
            if (cancelled) return;
            const statuses = await Promise.all(
              printers.map((p) => api.getPrinterStatus(p.id).catch(() => null)),
            );
            const results: PrinterWithCalibrations[] = [];
            for (let i = 0; i < printers.length; i++) {
              if (cancelled) return;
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
                  // Printer may not support K-profiles
                }
              }
              results.push({ printer: { ...printer, connected }, calibrations });
            }
            if (!cancelled) fetchedCalibrations = results;
          } catch (e) {
            console.error('Failed to fetch printer calibrations:', e);
          }
        })();
      }
    }
    return () => {
      cancelled = true;
    };
  });
  // Build filament options: cloud → local → fallback
  const filamentOptions = $derived.by(() =>
    buildFilamentOptions(cloudPresets, new Set(), localPresets, builtinFilaments),
  );
  // Extract brands from presets
  const baseAvailableBrands = $derived.by(() => {
    const presetBrands = extractBrandsFromPresets(cloudPresets, localPresets);
    const catalogBrands = colorCatalog
      .map((entry) => entry.manufacturer?.trim())
      .filter((brand): brand is string => !!brand);
    const brandSet = new Set<string>([...presetBrands, ...catalogBrands]);
    return Array.from(brandSet).sort((a, b) => a.localeCompare(b));
  });
  const baseAvailableMaterials = $derived.by(() => {
    const catalogMaterials = colorCatalog
      .map((entry) => entry.material?.trim())
      .filter((material): material is string => !!material);
    const materialSet = new Set<string>([...MATERIALS, ...catalogMaterials]);
    return Array.from(materialSet).sort((a, b) => a.localeCompare(b));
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
      if (parsed.brand && parsed.material) {
        pairs.push({ brand: parsed.brand, material: parsed.material });
      }
    }

    for (const preset of localPresets) {
      const parsed = parsePresetName(preset.name);
      const brand = preset.filament_vendor?.trim() || parsed.brand;
      const material = parsed.material;
      if (brand && material) {
        pairs.push({ brand, material });
      }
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
  // Find selected preset option
  const selectedPresetOption = $derived.by(() => findPresetOption(formData.slicer_filament, filamentOptions));
  // Reset form when modal opens/closes or spool changes
  $effect(() => {
    void isOpen;
    void spool;
    void mode;
    void isCopying;
    return untrack(() => {
      if (isOpen) {
        if (spool) {
          // Legacy rows may carry a malformed rgba (e.g. the 7-char 'FFFFFFF'
          // from #1055 before the create/update pattern was enforced). The
          // backend SpoolUpdate schema rejects non-8-char hex on PATCH, so
          // re-submitting a malformed value would 422 every edit on that spool
          // — even edits that don't touch color. Normalize on load: any value
          // that isn't exactly 8 hex chars falls back to the default, so the
          // user can save unrelated fields (weight, material, note) without
          // first being forced to fix a color they may not even be aware is
          // broken. Saving also purges the bad value from the DB.
          const validRgba = spool.rgba && /^[0-9A-Fa-f]{8}$/.test(spool.rgba) ? spool.rgba : '808080FF';
          formData = {
            material: spool.material || '',
            subtype: spool.subtype || '',
            brand: spool.brand || '',
            // #1319: leave color_name blank when the backend reports it was
            // synthesised from subtype — otherwise the form would round-trip
            // the synth value to Spoolman on save as if the user had set it,
            // which is what produced the "color reverts to subtype" symptom.
            color_name: spool.color_name_is_synthesized ? '' : spool.color_name || '',
            rgba: validRgba,
            extra_colors: spool.extra_colors || '',
            effect_type: spool.effect_type || '',
            label_weight: spool.label_weight || 1000,
            core_weight: spool.core_weight || 250,
            core_weight_catalog_id: spool.core_weight_catalog_id ?? null,
            weight_used: isCopying ? 0 : spool.weight_used || 0,
            slicer_filament: spool.slicer_filament || '',
            note: spool.note || '',
            cost_per_kg: spool.cost_per_kg ?? null,
            category: spool.category || '',
            low_stock_threshold_pct: spool.low_stock_threshold_pct ?? null,
            location_id: spool.location_id ?? null,
            spoolman_filament_id: null,
          };
          presetInputValue = spool.slicer_filament_name || spool.slicer_filament || '';
          // Quick Add is only offered for new spools, so edit and copy never inherit it.
          quickAdd = false;

          // Load K-profiles for this spool
          if (spool.k_profiles && spool.k_profiles.length > 0) {
            const profileKeys = new Set<string>();
            for (const p of spool.k_profiles) {
              if (p.cali_idx !== null && p.cali_idx !== undefined) {
                profileKeys.add(`${p.printer_id}:${p.cali_idx}:${p.extruder ?? 'null'}`);
              }
            }
            selectedProfiles = profileKeys;
          } else {
            selectedProfiles = new Set();
          }
        } else {
          formData = defaultFormData;
          presetInputValue = '';
          selectedProfiles = new Set();
          quickAdd = loadQuickAddPreference();
          quantity = 1;
        }
        errors = {};
        activeTab = 'filament';
        weightTouched = false;
        locationIdTouched = false;
      }
    });
  });
  // Legacy rows may have storage_location text but no location_id yet — link when catalog loads.
  $effect(() => {
    if (!isOpen || !spool || locationIdTouched || formData.location_id != null) return;
    const legacy = spool.storage_location?.trim();
    if (!legacy || storageLocations.length === 0) return;
    const match = storageLocations.find((l) => l.name.toLowerCase() === legacy.toLowerCase());
    if (match) {
      formData = formData.location_id === match.id ? formData : { ...formData, location_id: match.id };
    }
  });
  // Expand all printers in PA profile section when calibrations are available
  $effect(() => {
    if (isOpen && resolvedCalibrations.length > 0) {
      expandedPrinters = new Set(resolvedCalibrations.map((p) => String(p.printer.id)));
    }
  });
  // Update field helper
  const updateField = <K extends keyof SpoolFormData>(key: K, value: SpoolFormData[K]) => {
    const isLinkedField = SPOOLMAN_LINKED_FIELDS.has(key);
    if (spoolmanMode && isLinkedField && formData.spoolman_filament_id !== null) {
      showToast(t('inventory.spoolmanFilamentUnlinked'), 'info');
    }
    formData = {
      ...formData,
      [key]: value,
      ...(spoolmanMode && isLinkedField && formData.spoolman_filament_id !== null
        ? { spoolman_filament_id: null }
        : {}),
    };
    if (key === 'weight_used') weightTouched = true;
    if (key === 'location_id') locationIdTouched = true;
    if (errors[key]) {
      errors = { ...errors, [key]: undefined };
    }
  };
  // Prefill form from a Spoolman filament catalog entry
  // Match the subtype used by Spoolman
  const handleFilamentSelect = (filament: SpoolmanFilamentEntry) => {
    const material = filament.material || '';
    const name = filament.name || '';
    const subtype = material && name.startsWith(material) ? name.slice(material.length).trim() : name;
    const rawHex = (filament.color_hex ?? '').replace('#', '').toUpperCase();
    // Guard against short/malformed hex values — must be exactly 6 hex chars
    const colorHex = /^[0-9A-F]{6}$/.test(rawHex) ? rawHex : '808080';
    formData = {
      ...formData,
      spoolman_filament_id: filament.id,
      material,
      subtype,
      brand: filament.vendor?.name || '',
      rgba: `${colorHex}FF`,
      color_name: filament.color_name || '',
      label_weight: filament.weight ?? formData.label_weight,
    };
    showToast(t('inventory.spoolmanFilamentSelected'), 'success');
  };
  // Handle color selection
  const handleColorUsed = (color: ColorPreset) => {
    recentColors = saveRecentColor(color, recentColors);
  };
  // Mutations dispatch through inventory source adapter.
  const addSpoolMutation = createMutation({
    mutationFn: (data: Record<string, unknown>) => inventory.create(data as SpoolData),
    onSuccess: async (newSpool) => {
      if (newSpool?.id) {
        const ok = await saveKProfiles(newSpool.id);
        if (!ok) return;
      }
      await refreshSpoolQueries();
      if (onSpoolsCreated) onSpoolsCreated([newSpool]);
      showToast(t('inventory.spoolCreated'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.saveFailed'), 'error');
      }
    },
  });
  const bulkCreateMutation = createMutation({
    mutationFn: ({ data, qty }: { data: Record<string, unknown>; qty: number }) =>
      inventory.bulkCreate(data as SpoolData, qty),
    onSuccess: async (result) => {
      const { created: createdSpools, failed, requested } = normalizeBulkCreate(result);

      if (selectedProfiles.size > 0) {
        for (const s of createdSpools) {
          await saveKProfiles(s.id);
        }
      }
      await refreshSpoolQueries();
      if (onSpoolsCreated) onSpoolsCreated(createdSpools);
      if (failed > 0) {
        showToast(
          t('inventory.spoolsPartiallyCreated', {
            created: createdSpools.length,
            total: requested,
          }),
          'warning',
        );
      } else {
        showToast(t('inventory.spoolsCreated', { count: createdSpools.length }), 'success');
      }
      onClose();
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.saveFailed'), 'error');
      }
    },
  });
  const updateMutation = createMutation({
    mutationFn: (data: Record<string, unknown>) => inventory.update(spool!.id, data as Partial<SpoolData>),
    onSuccess: async () => {
      if (spool?.id) {
        const ok = await saveKProfiles(spool.id);
        if (!ok) return;
      }
      await refreshSpoolQueries();
      showToast(t('inventory.spoolUpdated'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.saveFailed'), 'error');
      }
    },
  });
  const deleteTagMutation = createMutation({
    mutationFn: () => inventory.update(spool!.id, CLEAR_TAG_PAYLOAD),
    onSuccess: async () => {
      await refreshSpoolQueries();
      showToast(t('inventory.rfidCleared', 'RFID tag cleared'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 503) {
        showToast(t('inventory.spoolmanUnreachable'), 'error');
      } else {
        showToast(t('inventory.tagClearFailed'), 'error');
      }
    },
  });
  // Fetch assignment for this spool (to show Unassign button). In Spoolman mode
  // the slot assignment lives in the spoolman_slot_assignments table keyed by
  // spoolman_spool_id, not in the legacy spool_assignments table — #1336 was the
  // resulting "Unassign button is always disabled" report.
  const assignmentsQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.assignments,
    queryFn: () => api.getAssignments(),
    enabled: isOpen && isEditing && !spoolmanMode,
  }));
  const { data: assignments } = $derived(assignmentsQuery.current);
  const spoolmanSlotAssignmentsQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.spoolmanAssignments,
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: isOpen && isEditing && spoolmanMode,
  }));
  const { data: spoolmanSlotAssignments } = $derived(spoolmanSlotAssignmentsQuery.current);
  const spoolAssignment = $derived.by(() => {
    if (!spool) return undefined;
    if (spoolmanMode) {
      return spoolmanSlotAssignments?.find((a) => a.spoolman_spool_id === spool.id);
    }
    return assignments?.find((a) => a.spool_id === spool.id);
  });
  // Read inventory + settings caches (already populated by InventoryPage) to
  // drive the category autocomplete and low-stock-threshold placeholder. #729
  const allSpoolsQuery = createQuery(() => ({
    queryKey: inventoryQueryKeys.spools(source),
    queryFn: inventory.getSpools,
    enabled: isOpen,
  }));
  const { data: allSpools } = $derived(allSpoolsQuery.current);
  const settingsForFormQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
    enabled: isOpen,
  }));
  const { data: settingsForForm } = $derived(settingsForFormQuery.current);
  const availableCategories = $derived.by(() => {
    const set = new Set<string>();
    for (const s of allSpools ?? []) {
      const c = s.category?.trim();
      if (c) set.add(c);
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b));
  });
  const globalLowStockThreshold = $derived(settingsForForm?.low_stock_threshold ?? 20);
  const unassignMutation = createMutation({
    mutationFn: async () => {
      if (!spool || !spoolAssignment) throw new Error('No assignment');
      await inventory.unassign(spool.id, spoolAssignment);
    },
    onSuccess: async () => {
      await invalidateInventoryAssignments(queryClient, source);
      showToast(t('inventory.unassignSuccess', 'Spool unassigned'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });
  // Save K-profiles for selected calibrations. Returns false if any error occurred.
  const saveKProfiles = async (spoolId: number): Promise<boolean> => {
    const saveApi = inventory.saveKProfiles;

    if (selectedProfiles.size === 0) {
      try {
        await saveApi(spoolId, []);
        return true;
      } catch (e) {
        console.error('Failed to save K-profiles:', e);
        showToast(t('inventory.kProfileSaveFailed'), 'warning');
        return false;
      }
    }

    const profiles: SpoolKProfileInput[] = [];
    let dropped = 0;
    for (const key of selectedProfiles) {
      const [printerIdStr, caliIdxStr, extruderStr] = key.split(':');
      const printerId = parseInt(printerIdStr);
      const caliIdx = parseInt(caliIdxStr);
      const extruder = extruderStr === 'null' ? 0 : parseInt(extruderStr);

      const pc = resolvedCalibrations.find((p) => p.printer.id === printerId);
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
        } else {
          dropped++;
        }
      } else {
        dropped++;
      }
    }

    if (dropped > 0) {
      console.error(
        `saveKProfiles: ${dropped} profile key(s) could not be resolved`,
        Array.from(selectedProfiles),
      );
      showToast(t('inventory.kProfileSaveFailed'), 'warning');
      return false;
    }

    if (profiles.length > 0) {
      try {
        await saveApi(spoolId, profiles);
        return true;
      } catch (e) {
        console.error('Failed to save K-profiles:', e);
        showToast(t('inventory.kProfileSaveFailed'), 'warning');
        return false;
      }
    }

    return true;
  };
  // Keep keyboard focus in the editor and restore the opener on dismissal.
  $effect(() => {
    if (!isOpen) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef;
    if (!dialog) return;
    const focusableElements = () =>
      Array.from(
        dialog.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], [tabindex]'),
      ).filter(
        (element) =>
          element.tabIndex >= 0 && !element.matches(':disabled') && element.getClientRects().length > 0,
      );
    (focusableElements()[0] ?? dialog).focus();
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      } else if (e.key === 'Tab') {
        const elements = focusableElements();
        const first = elements[0] ?? dialog;
        const last = elements[elements.length - 1] ?? dialog;
        if (
          !dialog.contains(document.activeElement) ||
          document.activeElement === (e.shiftKey ? first : last)
        ) {
          e.preventDefault();
          (e.shiftKey ? last : first).focus();
        }
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      if (opener?.isConnected) opener.focus();
    };
  });
  const handleSubmit = () => {
    const validation = validateForm(formData, quickAdd, spoolmanMode);
    if (!validation.isValid) {
      errors = validation.errors;
      if (
        validation.errors.slicer_filament ||
        validation.errors.material ||
        validation.errors.brand ||
        validation.errors.subtype
      ) {
        activeTab = 'filament';
      }
      return;
    }

    // Find preset name from selected option
    const presetName = selectedPresetOption?.displayName || presetInputValue || null;

    const data: Record<string, unknown> = {
      material: formData.material || null,
      subtype: formData.subtype || null,
      brand: formData.brand || null,
      color_name: formData.color_name || null,
      rgba: formData.rgba || null,
      extra_colors: formData.extra_colors || null,
      effect_type: formData.effect_type || null,
      label_weight: formData.label_weight,
      ...(spoolmanMode
        ? {}
        : { core_weight: formData.core_weight, core_weight_catalog_id: formData.core_weight_catalog_id }),
      slicer_filament: formData.slicer_filament || null,
      slicer_filament_name: presetName,
      nozzle_temp_min: null,
      nozzle_temp_max: null,
      note: formData.note || null,
      cost_per_kg: formData.cost_per_kg,
      category: formData.category.trim() || null,
      low_stock_threshold_pct: formData.low_stock_threshold_pct,
      ...(spoolmanMode ? { spoolman_filament_id: formData.spoolman_filament_id } : {}),
    };

    // Only send weight_used when creating or when explicitly changed by the user.
    // This prevents stale cached values from overwriting usage-tracker data.
    if (!isEditing || weightTouched) {
      data.weight_used = formData.weight_used;
    }

    // Only send location_id when creating or when explicitly changed by the user.
    // Backend derives storage_location; omitting on untouched edit avoids stale overwrites.
    if (!isEditing || locationIdTouched) {
      data.location_id = formData.location_id;
    }

    if (isEditing) {
      updateMutation.mutate(data);
    } else if (quantity > 1) {
      bulkCreateMutation.mutate({ data, qty: quantity });
    } else {
      addSpoolMutation.mutate(data);
    }
  };
  const isPending = $derived(
    addSpoolMutation.isPending ||
      bulkCreateMutation.isPending ||
      updateMutation.isPending ||
      deleteTagMutation.isPending ||
      unassignMutation.isPending,
  );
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

{#if isOpen}<div class="fixed inset-0 z-50 flex items-center justify-center">
    <div class="absolute inset-0 bg-black/60 backdrop-blur-sm" use:dismissOutside={onClose}></div>
    <div
      bind:this={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby="spool-form-title"
      tabindex={-1}
      class="relative w-full max-w-xl mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] flex flex-col"
    >
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary flex-shrink-0">
        <h2 id="spool-form-title" class="text-lg font-semibold text-white flex items-baseline gap-2">
          {isEditing
            ? t('inventory.editSpool')
            : isCopying
              ? t('inventory.copySpool')
              : t('inventory.addSpool')}
          {#if isEditing && spool}<span class="text-sm font-mono text-bambu-gray">#{spool.id}</span>{/if}
        </h2>
        <button
          onclick={onClose}
          aria-label={t('common.close')}
          class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      {#if mode === 'create'}<div
          class="flex items-center justify-between px-4 py-2 border-b border-bambu-dark-tertiary flex-shrink-0"
        >
          <div class="flex items-center gap-2">
            <Zap class="w-4 h-4 text-amber-600 dark:text-amber-400" />
            <span class="text-sm text-white">{t('inventory.quickAdd')}</span>
          </div>
          <button
            type="button"
            role="switch"
            aria-label={t('inventory.quickAdd')}
            aria-checked={quickAdd}
            onclick={() => {
              quickAdd = !quickAdd;
              saveQuickAddPreference(quickAdd);
              if (quickAdd) activeTab = 'filament';
            }}
            class={`relative inline-flex h-5 w-9 items-center rounded-full transition-colors ${
              quickAdd ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
          >
            <span
              class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                quickAdd ? 'translate-x-4' : 'translate-x-0.5'
              }`}
            ></span>
          </button>
        </div>{/if}

      <div class="flex border-b border-bambu-dark-tertiary flex-shrink-0">
        <button
          onclick={() => (activeTab = 'filament')}
          class={`flex-1 px-4 py-2.5 text-sm font-medium flex items-center justify-center gap-2 transition-colors ${
            activeTab === 'filament'
              ? 'text-bambu-green border-b-2 border-bambu-green'
              : 'text-bambu-gray hover:text-white'
          }`}
        >
          <Palette class="w-4 h-4" />
          {t('inventory.filamentInfoTab')}
        </button>
        {#if !quickAdd}<button
            onclick={() => (activeTab = 'pa-profile')}
            class={`flex-1 px-4 py-2.5 text-sm font-medium flex items-center justify-center gap-2 transition-colors ${
              activeTab === 'pa-profile'
                ? 'text-bambu-green border-b-2 border-bambu-green'
                : 'text-bambu-gray hover:text-white'
            }`}
          >
            <Beaker class="w-4 h-4" />
            {t('inventory.paProfileTab')}
            {#if selectedProfileCount > 0}<span
                class="text-xs px-1.5 py-0.5 rounded-full bg-bambu-green/20 text-bambu-green"
              >
                {selectedProfileCount}
              </span>{/if}
          </button>{/if}
      </div>

      <div class="p-4 overflow-y-auto flex-1" use:styles={{ scrollbarGutter: 'stable' }}>
        {#if activeTab === 'filament'}<div class="space-y-6">
            {#if spoolmanMode && !isEditing}<div>
                {#if filamentsError}<p class="text-sm text-red-700 dark:text-red-400 px-1">
                    {t('inventory.spoolmanCatalogLoadFailed')}
                  </p>{:else}<SpoolmanFilamentPicker
                    filaments={spoolmanFilaments}
                    isLoading={isLoadingFilaments}
                    selectedId={formData.spoolman_filament_id}
                    onSelect={handleFilamentSelect}
                  />{/if}
              </div>{/if}

            <div>
              <h3 class="text-sm font-semibold text-bambu-gray uppercase tracking-wide mb-3">
                {t('inventory.filamentInfo')}
              </h3>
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
            </div>

            <div>
              <h3 class="text-sm font-semibold text-bambu-gray uppercase tracking-wide mb-3">
                {t('inventory.color')}
              </h3>
              <ColorSection
                {formData}
                {updateField}
                {recentColors}
                onColorUsed={handleColorUsed}
                catalogColors={colorCatalog}
              />
            </div>

            <div>
              <h3 class="text-sm font-semibold text-bambu-gray uppercase tracking-wide mb-3">
                {t('inventory.additional')}
              </h3>
              <AdditionalSection
                {formData}
                {updateField}
                {spoolCatalog}
                {currencySymbol}
                {availableCategories}
                availableLocations={storageLocations}
                onCreateLocation={async (name) => {
                  try {
                    const created = await api.createLocation({ name });
                    storageLocations = [...storageLocations, { id: created.id, name: created.name }].sort(
                      (a, b) => a.name.localeCompare(b.name),
                    );
                    await invalidateInventoryLocations(queryClient);
                    return { id: created.id, name: created.name };
                  } catch (e) {
                    // Surface the backend's actual error so the user can
                    // distinguish 409 duplicate / 400 validation / 500 from
                    // a generic "save failed" message.
                    console.error(e);
                    const message = e instanceof Error ? e.message : t('locations.saveFailed');
                    showToast(message || t('locations.saveFailed'), 'error');
                    return null;
                  }
                }}
                {globalLowStockThreshold}
                {spoolmanMode}
              />
            </div>

            {#if isEditing && spool && !spoolmanMode}<div>
                <SpoolUsageHistory spoolId={spool.id} />
              </div>{/if}
          </div>{:else}<PAProfileSection
            {formData}
            {updateField}
            printersWithCalibrations={resolvedCalibrations}
            {selectedProfiles}
            {setSelectedProfiles}
            {expandedPrinters}
            {setExpandedPrinters}
          />{/if}
      </div>

      <div class="flex gap-2 p-4 border-t border-bambu-dark-tertiary flex-shrink-0">
        {#if isEditing}<div class="flex gap-2 mr-auto">
            <Button
              variant="secondary"
              onclick={() => deleteTagMutation.mutate()}
              disabled={isPending || !spool?.tag_uid}
            >
              <Tag class="w-4 h-4" />
              {t('inventory.clearRfid', 'Clear RFID Tag')}
            </Button>
            <Button
              variant="secondary"
              onclick={() => unassignMutation.mutate()}
              disabled={isPending || !spoolAssignment}
            >
              <Unlink class="w-4 h-4" />
              {t('inventory.unassignSpool', 'Unassign')}
            </Button>
          </div>{/if}
        <div class="flex gap-2 ml-auto">
          <Button variant="secondary" onclick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button onclick={handleSubmit} disabled={isPending}>
            {#if isPending}
              <Loader2 class="w-4 h-4 animate-spin" />
              {t('common.saving')}
            {:else}
              <Save class="w-4 h-4" />
              {isEditing ? t('common.save') : isCopying ? t('inventory.copySpool') : t('inventory.addSpool')}
            {/if}
          </Button>
        </div>
      </div>
    </div>
  </div>{/if}
