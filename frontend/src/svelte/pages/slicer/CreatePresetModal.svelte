<script lang="ts">
  import {
    Loader2,
    X,
    Save,
    Search,
    Plus,
    Upload,
    Download,
    Sparkles,
    Check,
    AlertCircle,
    Code,
    Sliders,
    List,
    Eye,
    EyeOff,
    GitCompare,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import {
    type SlicerSetting,
    type SlicerSettingsResponse,
    type SlicerSettingDetail,
    type SlicerSettingCreate,
    type FieldDefinition,
  } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { untrack } from 'svelte';
  import { createQuery, createMutation, queryClient } from '../inventory/query.svelte';
  import {
    type TFunction,
    isUserPreset,
    type EditorTab,
    type CustomTemplate,
    loadCustomTemplates,
    isSettings,
    saveCustomTemplates,
  } from './profiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import DiffModal from './DiffModal.svelte';
  const formId = $props.id();
  let {
    onClose,
    initialData,
    allPresets,
    t,
  }: {
    onClose: () => void;
    initialData?: {
      type: string;
      name: string;
      base_id: string;
      setting: Record<string, unknown>;
      setting_id?: string;
    };
    allPresets: SlicerSettingsResponse;
    t: TFunction;
  } = $props();
  // Editing mode if initialData has setting_id
  const isEditMode = $derived(!!initialData?.setting_id);
  let activeTab = $state<EditorTab>('common');
  let presetType = $state<'filament' | 'print' | 'printer'>(
    untrack(() => (initialData?.type as 'filament' | 'print' | 'printer') || 'filament'),
  );
  let name = $state(
    untrack(() => (initialData?.name ? (isEditMode ? initialData.name : `${initialData.name} (Copy)`) : '')),
  );
  let baseId = $state(untrack(() => initialData?.base_id || ''));
  let baseName = $state('');
  let settingsObj = $state<Record<string, unknown>>(untrack(() => initialData?.setting || { inherits: '' }));
  let jsonText = $state(untrack(() => JSON.stringify(initialData?.setting || { inherits: '' }, null, 2)));
  let jsonError = $state<string | null>(null);
  let fieldSearch = $state('');
  let isDragging = $state(false);
  let customFieldKey = $state('');
  let showCustomFieldInput = $state(false);
  let customTemplates = $state<CustomTemplate[]>(loadCustomTemplates());
  let showSaveTemplate = $state(false);
  let newTemplateName = $state('');
  let newTemplateDesc = $state('');
  let newTemplateShowInModal = $state(true);
  let appliedTemplateName = $state<string | null>(null);
  let showDiffModal = $state(false);
  // Fetch ALL preset details for the current type to discover all available fields
  const presetsOfType = $derived.by(() => {
    const typeMap: Record<string, SlicerSetting[]> = {
      filament: allPresets.filament,
      print: allPresets.process,
      printer: allPresets.printer,
    };
    return typeMap[presetType] || [];
  });
  // Only fetch details for USER presets (not Bambu's built-in ones which return 500)
  const userPresetsOfType = $derived.by(() => {
    return presetsOfType.filter((p) => isUserPreset(p.setting_id));
  });
  // Fetch field definitions from API (cached, only loaded once per type)
  const fieldDefinitionsQuery = createQuery(() => ({
    queryKey: ['cloudFields', presetType],
    queryFn: () => api.getCloudFields(presetType === 'print' ? 'process' : presetType),
    staleTime: 1000 * 60 * 60, // Cache for 1 hour
  }));
  const { data: fieldDefinitions } = $derived(fieldDefinitionsQuery.current);
  // Fetch details for user presets of this type (for field discovery)
  const allPresetDetailsQuery = createQuery(() => ({
    queryKey: ['allPresetDetails', presetType, userPresetsOfType.map((p) => p.setting_id).join(',')],
    queryFn: async () => {
      // Fetch all preset details in parallel (limit concurrency to avoid overwhelming API)
      const results: Record<string, SlicerSettingDetail> = {};
      const batchSize = 5;
      for (let i = 0; i < userPresetsOfType.length; i += batchSize) {
        const batch = userPresetsOfType.slice(i, i + batchSize);
        const batchResults = await Promise.all(
          batch.map(async (preset) => {
            try {
              const detail = await api.getCloudSettingDetail(preset.setting_id);
              return { id: preset.setting_id, detail };
            } catch {
              return null;
            }
          }),
        );
        batchResults.forEach((r) => {
          if (r) results[r.id] = r.detail;
        });
      }
      return results;
    },
    enabled: userPresetsOfType.length > 0,
    staleTime: 1000 * 60 * 10, // Cache for 10 minutes
  }));
  const { data: allPresetDetails } = $derived(allPresetDetailsQuery.current);
  // Fetch base preset details (works for both user presets and built-in presets with new API version)
  const basePresetDetailQuery = createQuery<SlicerSettingDetail>(() => ({
    queryKey: ['cloudSettingDetail', baseId],
    queryFn: () => api.getCloudSettingDetail(baseId),
    enabled: !!baseId,
  }));
  const { data: basePresetDetail, isLoading: isLoadingBasePreset } = $derived(basePresetDetailQuery.current);
  // Sync JSON text with settings object
  $effect(() => {
    if (activeTab !== 'json') {
      jsonText = JSON.stringify(settingsObj, null, 2);
    }
  });
  // Get presets filtered by selected type - only built-in presets allowed as base
  // (Bambu Cloud only allows custom presets to inherit from built-in presets)
  const availableBasePresets = $derived.by(() => {
    const typeMap: Record<string, SlicerSetting[]> = {
      filament: allPresets.filament,
      print: allPresets.process,
      printer: allPresets.printer,
    };
    return (typeMap[presetType] || [])
      .filter((p) => !isUserPreset(p.setting_id)) // Only built-in presets
      .sort((a, b) => a.name.localeCompare(b.name));
  });
  // Set inherits field when base preset changes (don't pre-fill all values - they show as placeholders)
  // In edit mode, don't reset settingsObj - keep the saved values
  $effect(() => {
    if (!baseId) return;

    const preset = availableBasePresets.find((p) => p.setting_id === baseId);
    if (preset) {
      baseName = preset.name;
      // Don't reset settings in edit mode - keep saved values
      if (!isEditMode) {
        settingsObj = { inherits: preset.name };
        jsonText = JSON.stringify({ inherits: preset.name }, null, 2);
      }
    }
  });
  // Build dynamic fields list: merge API definitions with discovered fields from user presets
  const dynamicFields = $derived.by(() => {
    // Use API field definitions if available
    const knownFields: FieldDefinition[] = fieldDefinitions?.fields || [];
    const knownKeySet = new Set(knownFields.map((f) => f.key));

    // Collect all unique field keys from ALL user presets of this type
    const discoveredKeys = new Set<string>();
    const excludeKeys = new Set(['inherits', 'updated_time', 'compatible_printers', 'compatible_prints']);

    // From all preset details
    if (allPresetDetails) {
      Object.values(allPresetDetails).forEach((detail) => {
        if (detail?.setting) {
          Object.keys(detail.setting).forEach((key) => {
            if (!knownKeySet.has(key) && !excludeKeys.has(key)) {
              discoveredKeys.add(key);
            }
          });
        }
      });
    }

    // From current settings (in case user added custom fields)
    Object.keys(settingsObj).forEach((key) => {
      if (!knownKeySet.has(key) && !excludeKeys.has(key)) {
        discoveredKeys.add(key);
      }
    });

    // Create field definitions for discovered keys (generic text inputs)
    const discoveredFields: FieldDefinition[] = Array.from(discoveredKeys)
      .sort()
      .map((key) => ({
        key,
        label: key.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase()),
        type: 'text' as const,
        category: 'discovered',
        description: t('profiles.presets.discoveredFromPresets'),
      }));

    return [...knownFields, ...discoveredFields];
  });
  // Filter fields for search
  const filteredFields = $derived(
    dynamicFields.filter(
      (f) =>
        f.label.toLowerCase().includes(fieldSearch.toLowerCase()) ||
        f.key.toLowerCase().includes(fieldSearch.toLowerCase()),
    ),
  );
  // Add a custom field
  const addCustomField = () => {
    if (customFieldKey.trim()) {
      const key = customFieldKey.trim().toLowerCase().replace(/\s+/g, '_');
      updateField(key, '');
      customFieldKey = '';
      showCustomFieldInput = false;
      showToast(t('profiles.presets.toast.fieldAdded', { key }));
    }
  };
  // Update a single field
  const updateField = (key: string, value: unknown) => {
    if (value === '' || value === undefined) delete settingsObj[key];
    else settingsObj = { ...settingsObj, [key]: value };
  };
  // Apply a template
  const applyTemplate = (template: { name: string; settings: Record<string, unknown> }) => {
    settingsObj = { ...settingsObj, ...template.settings };
    appliedTemplateName = template.name;
    showToast(t('profiles.templates.toast.applied'));
  };
  // Save current settings as a template
  const saveAsTemplate = () => {
    if (!newTemplateName.trim()) return;
    const overrides = { ...settingsObj };
    delete overrides.inherits;
    if (Object.keys(overrides).length === 0) {
      showToast(t('profiles.presets.noOverridesToSave'), 'error');
      return;
    }
    const newTemplate: CustomTemplate = {
      id: Date.now().toString(),
      name: newTemplateName.trim(),
      description: newTemplateDesc.trim() || t('profiles.presets.customTemplate'),
      type: presetType,
      settings: overrides,
      showInModal: newTemplateShowInModal,
    };
    const updated = [...customTemplates, newTemplate];
    customTemplates = updated;
    saveCustomTemplates(updated);
    showSaveTemplate = false;
    newTemplateName = '';
    newTemplateDesc = '';
    newTemplateShowInModal = true;
    showToast(t('profiles.templates.toast.created'));
  };
  // Get templates for current type (only those marked to show in modals)
  const templatesForType = $derived.by(() => {
    return customTemplates.filter((t) => t.type === presetType && t.showInModal);
  });
  // Handle JSON edit
  const handleJsonChange = (text: string) => {
    jsonText = text;
    try {
      const parsed: unknown = JSON.parse(text);
      if (!isSettings(parsed)) {
        jsonError = t('profiles.presets.invalidJson', {
          defaultValue: 'Enter a JSON object with preset settings.',
        });
        return;
      }
      settingsObj = parsed;
      jsonError = null;
    } catch (e) {
      jsonError = (e as Error).message;
    }
  };
  // Both drop and file selection accept an exported preset or a settings-only file.
  async function importSettings(file: File) {
    try {
      const parsed: unknown = JSON.parse(await file.text());
      const settings = isSettings(parsed) && Object.hasOwn(parsed, 'setting') ? parsed.setting : parsed;
      if (!isSettings(settings)) throw new TypeError('Expected preset settings');
      settingsObj = { ...settingsObj, ...settings };
      jsonText = JSON.stringify(settingsObj, null, 2);
      jsonError = null;
      showToast(t('profiles.presets.fileImported', { defaultValue: 'Preset settings imported.' }));
    } catch {
      showToast(
        t('profiles.presets.invalidJsonFile', {
          defaultValue: 'Could not import preset settings. Choose a valid JSON file.',
        }),
        'error',
      );
    }
  }
  function handleFileDrop(e: DragEvent) {
    e.preventDefault();
    isDragging = false;
    const file = e.dataTransfer?.files[0];
    if (file?.name.endsWith('.json')) void importSettings(file);
  }
  const createPreset = createMutation({
    mutationFn: () => {
      const finalSettings = { ...settingsObj };
      const settingsIdKey =
        presetType === 'filament'
          ? 'filament_settings_id'
          : presetType === 'print'
            ? 'print_settings_id'
            : 'printer_settings_id';
      finalSettings[settingsIdKey] = `"${name}"`;

      const data: SlicerSettingCreate = { type: presetType, name, base_id: baseId, setting: finalSettings };
      return api.createCloudSetting(data);
    },
    onSuccess: async () => {
      showToast(t('profiles.presets.toast.created'));
      // Force immediate refetch of the settings list
      await queryClient.refetchQueries({ queryKey: ['cloudSettings'] });
      onClose();
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const updateMutation = createMutation({
    mutationFn: () => {
      if (!initialData?.setting_id) throw new Error(t('profiles.presets.noSettingId'));
      return api.updateCloudSetting(initialData.setting_id, { name, setting: settingsObj });
    },
    onSuccess: async () => {
      showToast(t('profiles.presets.toast.updated'));
      // Clear all detail caches to ensure fresh data
      queryClient.removeQueries({ queryKey: ['cloudSettingDetail'] });
      // Force immediate refetch of the settings list
      await queryClient.refetchQueries({ queryKey: ['cloudSettings'] });
      onClose();
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const saveMutation = $derived(isEditMode ? updateMutation : createPreset);
  // Check if base preset inherits from another preset (for user presets that only store overrides)
  const inheritedPresetName = $derived(basePresetDetail?.setting?.inherits as string | undefined);
  const inheritedPreset = $derived(
    inheritedPresetName ? availableBasePresets.find((p) => p.name === inheritedPresetName) : undefined,
  );
  // Fetch the inherited preset's full values (if applicable)
  const inheritedPresetDetailQuery = createQuery<SlicerSettingDetail>(() => ({
    queryKey: ['cloudSettingDetail', inheritedPreset?.setting_id],
    queryFn: () => api.getCloudSettingDetail(inheritedPreset!.setting_id),
    enabled: !!inheritedPreset?.setting_id,
  }));
  const { data: inheritedPresetDetail } = $derived(inheritedPresetDetailQuery.current);
  // Get base preset values - merge inherited values with overrides
  const basePresetValues = $derived.by(() => {
    // Start with inherited preset's values (full base)
    const inheritedValues = (inheritedPresetDetail?.setting as Record<string, unknown>) || {};

    // Get the selected preset's values (could be overrides only)
    const selectedValues = (basePresetDetail?.setting as Record<string, unknown>) || {};

    // Fallback to allPresetDetails if no dedicated query result
    const fallbackValues =
      baseId && allPresetDetails?.[baseId]?.setting
        ? (allPresetDetails[baseId].setting as Record<string, unknown>)
        : {};

    // Merge: inherited base values + selected preset overrides
    // Selected values take precedence
    return {
      ...inheritedValues,
      ...selectedValues,
      ...fallbackValues,
    };
  });
  // Format a value for display (handles arrays, objects, etc.)
  const formatValue = (val: unknown): string => {
    if (val === undefined || val === null) return '';
    if (Array.isArray(val)) {
      // For arrays, join with comma or take first value if all same
      const unique = [...new Set(val.map((v) => String(v)))];
      return unique.length === 1 ? unique[0] : val.join(', ');
    }
    return String(val);
  };
  // Render a field input
  // Get base preset settings for diff comparison
  const basePresetSettings = $derived.by(() => {
    if (!basePresetDetail?.setting) return {};
    return basePresetDetail.setting as Record<string, unknown>;
  });
</script>

{#snippet renderFieldInput(field: FieldDefinition)}{@const value = settingsObj[field.key] as
    string | number | boolean | undefined}
  {@const baseValue = basePresetValues[field.key]}
  {@const formattedBaseValue = formatValue(baseValue)}
  {@const placeholder = isLoadingBasePreset ? t('common.loading') : formattedBaseValue || ''}
  {@const baseClass =
    'w-full px-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none'}
  {#if field.type === 'boolean'}{@const isOn = value === '1' || (value === undefined && baseValue === '1')}
    <button
      type="button"
      aria-label={field.label}
      aria-pressed={isOn}
      onclick={() => updateField(field.key, value === '1' ? '0' : '1')}
      class={`w-8 h-5 rounded-full transition-colors ${isOn ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'}`}
    >
      <div
        class={`w-4 h-4 rounded-full bg-white shadow transition-transform ${isOn ? 'translate-x-3.5' : 'translate-x-0.5'}`}
      ></div>
    </button>
  {:else}
    {#if field.type === 'select'}<select
        aria-label={field.label}
        value={(value as string) || ''}
        onchange={(e) => updateField(field.key, e.currentTarget.value)}
        class={baseClass}
      >
        <option value="">{placeholder}</option>
        {#each field.options as opt (opt.value)}
          <option value={opt.value}>{opt.label}</option>
        {/each}
      </select>
    {:else}
      <div class="flex items-center gap-2">
        <input
          aria-label={field.label}
          type={field.type === 'number' ? 'number' : 'text'}
          value={value !== undefined ? String(value) : ''}
          oninput={(e) => updateField(field.key, e.currentTarget.value)}
          step={field.step}
          min={field.min}
          max={field.max}
          {placeholder}
          class={baseClass}
        />
        {#if field.unit}
          <span class="text-xs text-bambu-gray whitespace-nowrap">{field.unit}</span>
        {/if}
      </div>
    {/if}
  {/if}
{/snippet}
<div
  class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
  role="dialog"
  aria-modal="true"
  aria-label={t('profiles.presets.customizeSettings')}
  tabindex="-1"
  ondragover={(e) => {
    e.preventDefault();
    isDragging = true;
  }}
  ondragleave={() => (isDragging = false)}
  ondrop={handleFileDrop}
>
  {#if showDiffModal && baseId}
    <DiffModal
      onClose={() => (showDiffModal = false)}
      leftPreset={basePresetSettings}
      rightPreset={settingsObj}
      leftLabel={t('profiles.presets.baseLabel', { name: baseName || baseId })}
      rightLabel={t('profiles.presets.currentLabel', { name: name || t('profiles.presets.newPreset') })}
      {t}
    />
  {/if}
  <Card className="w-full max-w-6xl max-h-[90vh] flex flex-col overflow-y-auto">
    <CardContent className="p-0 flex flex-col h-full">
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div>
          <h2 class="text-xl font-semibold text-white">
            {isEditMode
              ? t('profiles.presets.editPreset')
              : initialData
                ? t('profiles.presets.duplicatePreset')
                : t('profiles.presets.createNewPreset')}
          </h2>
          <p class="text-sm text-bambu-gray mt-1">{t('profiles.presets.customizeSettings')}</p>
        </div>
        <div class="flex items-center gap-2">
          {#if baseId}
            <button
              onclick={() => (showDiffModal = true)}
              class="flex items-center gap-2 px-3 py-2 text-sm text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
              title={t('profiles.presets.compareWithBase')}
            >
              <GitCompare class="w-4 h-4" />
              {t('profiles.presets.compare')}
            </button>
          {/if}
          <button
            onclick={onClose}
            class="p-2 text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
          >
            <X class="w-5 h-5" />
          </button>
        </div>
      </div>
      {#if isDragging}
        <div
          class="absolute inset-0 bg-bambu-green/10 border-2 border-dashed border-bambu-green rounded-lg flex items-center justify-center z-10"
        >
          <div class="text-center">
            <Upload class="w-12 h-12 text-bambu-green mx-auto mb-2" />
            <p class="text-bambu-green font-medium">{t('profiles.presets.dropJsonToImport')}</p>
          </div>
        </div>
      {/if}
      <div class="p-4 border-b border-bambu-dark-tertiary space-y-3">
        <div class="grid grid-cols-3 gap-4 max-[640px]:grid-cols-1">
          <div>
            <label for={formId + '-0'} class="block text-sm text-bambu-gray mb-1">{t('common.type')}</label>
            <select
              id={formId + '-0'}
              value={presetType}
              onchange={(e) => {
                presetType = e.currentTarget.value as 'filament' | 'print' | 'printer';
                baseId = '';
              }}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="filament">{t('profiles.presets.types.filament')}</option>
              <option value="print">{t('profiles.presets.types.process')}</option>
              <option value="printer">{t('profiles.presets.types.printer')}</option>
            </select>
          </div>
          <div>
            <label for={formId + '-1'} class="block text-sm text-bambu-gray mb-1">
              {t('profiles.presets.basePreset')}
            </label>
            <select
              id={formId + '-1'}
              value={baseId}
              onchange={(e) => (baseId = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
            >
              <option value="">{t('profiles.presets.selectBasePreset')}</option>
              {#each availableBasePresets as preset (preset.setting_id)}
                <option value={preset.setting_id}>{preset.name}</option>
              {/each}
            </select>
          </div>
          <div>
            <label for={formId + '-2'} class="block text-sm text-bambu-gray mb-1">
              {t('profiles.presets.presetName')}
            </label>
            <input
              id={formId + '-2'}
              type="text"
              value={name}
              oninput={(e) => (name = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              placeholder={t('profiles.presets.myCustomPreset')}
            />
          </div>
        </div>
        {#if baseName}
          <div class="text-xs text-bambu-gray">
            <p class="flex items-center gap-1">
              <Check class="w-3 h-3 text-bambu-green" />
              {t('profiles.presets.inheritsFrom')} <span class="text-white">{baseName}</span>
              {#if isLoadingBasePreset}
                <Loader2 class="w-3 h-3 animate-spin ml-1" />
              {/if}
            </p>
          </div>
        {/if}
      </div>
      <div class="flex border-b border-bambu-dark-tertiary max-[640px]:flex-wrap max-[640px]:items-center">
        <button
          onclick={() => (activeTab = 'common')}
          class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
            activeTab === 'common'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-white border-transparent'
          }`}
        >
          <Sliders class="w-4 h-4" />
          {t('profiles.presets.tabs.common')}
        </button>
        <button
          onclick={() => (activeTab = 'fields')}
          class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
            activeTab === 'fields'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-white border-transparent'
          }`}
        >
          <List class="w-4 h-4" />
          {t('profiles.presets.tabs.allFields')}
        </button>
        <button
          onclick={() => (activeTab = 'json')}
          class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
            activeTab === 'json'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-white border-transparent'
          }`}
        >
          <Code class="w-4 h-4" /> JSON {#if jsonError}
            <AlertCircle class="w-3 h-3 text-red-600 dark:text-red-400" />
          {/if}
        </button>
        <div class="flex-1 max-[640px]:hidden"></div>
        <button
          onclick={() => {
            const exportData = {
              name,
              type: presetType,
              base_id: baseId,
              setting: settingsObj,
            };
            const blob = new Blob([JSON.stringify(exportData, null, 2)], { type: 'application/json' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = `${name || 'preset'}.json`;
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
            URL.revokeObjectURL(url);
            showToast(t('profiles.presets.toast.exported'));
          }}
          class="flex items-center gap-2 px-4 py-3 text-sm text-bambu-gray hover:text-white transition-colors"
          title={t('profiles.presets.exportToJson')}
        >
          <Download class="w-4 h-4" />
          {t('common.download')}
        </button>
        <button
          onclick={() => document.getElementById('file-import')?.click()}
          class="flex items-center gap-2 px-4 py-3 text-sm text-bambu-gray hover:text-white transition-colors"
          title={t('profiles.presets.importFromJson')}
        >
          <Upload class="w-4 h-4" />
          {t('common.upload')}
        </button>
        <input
          id="file-import"
          type="file"
          accept=".json"
          class="hidden"
          onchange={(e) => {
            const file = e.currentTarget.files?.[0];
            if (file) void importSettings(file);
            e.currentTarget.value = '';
          }}
        />
      </div>
      <div class="flex-1 p-4">
        {#if activeTab === 'common'}
          <div class="space-y-6">
            <div>
              <div class="flex items-center justify-between mb-3">
                <h3 class="text-sm font-medium text-white flex items-center gap-2">
                  <Sparkles class="w-4 h-4 text-amber-600 dark:text-amber-400" />
                  {t('profiles.templates.title')}
                </h3>
                {#if Object.keys(settingsObj).filter((k) => k !== 'inherits').length > 0}
                  <button
                    onclick={() => (showSaveTemplate = !showSaveTemplate)}
                    class="text-xs text-bambu-gray hover:text-white flex items-center gap-1 transition-colors"
                  >
                    <Save class="w-3 h-3" />
                    {t('profiles.presets.saveAsTemplate')}
                  </button>
                {/if}
              </div>
              {#if showSaveTemplate}
                <div class="mb-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
                  <div class="grid grid-cols-2 gap-2 mb-2">
                    <input
                      type="text"
                      value={newTemplateName}
                      oninput={(e) => (newTemplateName = e.currentTarget.value)}
                      placeholder={t('profiles.templates.namePlaceholder')}
                      class="px-3 py-1.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                      {@attach (node) => {
                        node.focus();
                      }}
                    />
                    <input
                      type="text"
                      value={newTemplateDesc}
                      oninput={(e) => (newTemplateDesc = e.currentTarget.value)}
                      placeholder={t('profiles.templates.descriptionPlaceholder')}
                      class="px-3 py-1.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                    />
                  </div>
                  <div class="flex items-center justify-between">
                    <div class="flex gap-2">
                      <Button size="sm" onclick={saveAsTemplate} disabled={!newTemplateName.trim()}>
                        <Save class="w-3 h-3" />
                        {t('common.save')}
                      </Button>
                      <Button size="sm" variant="secondary" onclick={() => (showSaveTemplate = false)}>
                        {t('common.cancel')}
                      </Button>
                    </div>
                    <button
                      onclick={() => (newTemplateShowInModal = !newTemplateShowInModal)}
                      class={`flex items-center gap-1.5 text-xs transition-colors ${
                        newTemplateShowInModal ? 'text-bambu-green' : 'text-bambu-gray hover:text-white'
                      }`}
                    >
                      {#if newTemplateShowInModal}
                        <Eye class="w-3.5 h-3.5" />
                      {:else}
                        <EyeOff class="w-3.5 h-3.5" />
                      {/if}
                      {newTemplateShowInModal
                        ? t('profiles.templates.shownInModals')
                        : t('profiles.templates.hiddenInModals')}
                    </button>
                  </div>
                </div>
              {/if}
              {#if appliedTemplateName}
                <div
                  class="mb-3 px-3 py-2 bg-bambu-green/10 border border-bambu-green/30 rounded-lg flex items-center gap-2"
                >
                  <Check class="w-4 h-4 text-bambu-green" />
                  <span class="text-sm text-bambu-green">
                    {t('profiles.presets.templateApplied')}
                    <span class="font-medium">{appliedTemplateName}</span>
                  </span>
                  <button
                    onclick={() => (appliedTemplateName = null)}
                    class="ml-auto text-bambu-green/70 hover:text-bambu-green"
                  >
                    <X class="w-4 h-4" />
                  </button>
                </div>
              {/if}
              <div class="grid grid-cols-3 gap-2">
                {#each templatesForType as template (template.id)}
                  <button
                    onclick={() => applyTemplate(template)}
                    class="p-3 text-left bg-bambu-dark border border-bambu-dark-tertiary rounded-lg hover:border-bambu-gray-dark transition-colors"
                  >
                    <p class="text-sm font-medium text-white">{template.name}</p>
                    <p class="text-xs text-bambu-gray mt-1">{template.description}</p>
                  </button>
                {/each}
                {#if templatesForType.length === 0}
                  <p class="col-span-3 text-center text-bambu-gray text-sm py-4">
                    {t('profiles.presets.noTemplatesSelected')}
                  </p>
                {/if}
              </div>
              <p class="text-xs text-bambu-gray-dark mt-2 text-center">
                {t('profiles.presets.manageTemplatesHint')}
              </p>
            </div>
            <div>
              <h3 class="text-sm font-medium text-white mb-3">{t('profiles.presets.commonSettings')}</h3>
              <div class="grid grid-cols-2 gap-x-6 gap-y-3">
                {#each dynamicFields.slice(0, 10) as field (field.key)}
                  <div
                    class="flex items-center justify-between gap-4 max-[640px]:flex-col max-[640px]:items-start"
                  >
                    <span class="text-sm text-bambu-gray flex-shrink-0">{field.label}</span>
                    <div class="w-48 max-[640px]:w-full">{@render renderFieldInput(field)}</div>
                  </div>
                {/each}
              </div>
            </div>
            {#if Object.keys(settingsObj).length > 1}
              <div>
                <h3 class="text-sm font-medium text-white mb-3">{t('profiles.presets.currentOverrides')}</h3>
                <div class="flex flex-wrap gap-2">
                  {#each Object.entries(settingsObj).filter(([k]) => k !== 'inherits') as [key, value] (key)}
                    <span
                      class="inline-flex items-center gap-1 px-2 py-1 bg-bambu-green/10 text-bambu-green text-xs rounded"
                    >
                      {key}: {String(value).slice(0, 20)}
                      <button onclick={() => updateField(key, undefined)} class="hover:text-white">
                        <X class="w-3 h-3" />
                      </button>
                    </span>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/if}
        {#if activeTab === 'fields'}
          <div class="grid grid-cols-2 gap-6" style="height: 400px">
            <div class="flex flex-col h-full overflow-hidden">
              <div class="flex items-center justify-between mb-3 flex-shrink-0">
                <h3 class="text-sm font-medium text-white">{t('profiles.presets.availableFields')}</h3>
                <span class="text-xs text-bambu-gray">
                  {allPresetDetails
                    ? t('profiles.templates.fieldsCount', { count: dynamicFields.length })
                    : t('common.loading')}
                </span>
              </div>
              <div class="relative mb-3 flex-shrink-0">
                <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
                <input
                  type="text"
                  value={fieldSearch}
                  oninput={(e) => (fieldSearch = e.currentTarget.value)}
                  placeholder={t('profiles.presets.searchFieldsPlaceholder')}
                  class="w-full pl-10 pr-4 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none"
                />
              </div>
              <div class="flex-1 overflow-y-auto space-y-1 pr-2 min-h-0">
                {#each filteredFields.filter((f) => !(f.key in settingsObj)) as field (field.key)}{@const baseVal =
                    basePresetValues[field.key]}
                  {@const formattedVal = formatValue(baseVal)}
                  <button
                    type="button"
                    onclick={() => {
                      // Add field directly (don't use updateField which deletes on empty)
                      settingsObj = { ...settingsObj, [field.key]: formattedVal || '' };
                    }}
                    class="w-full text-left flex items-center justify-between gap-2 p-2 rounded-lg hover:bg-bambu-dark-tertiary transition-colors cursor-pointer group"
                  >
                    <div class="min-w-0 flex-1">
                      <p class="text-sm text-white truncate">{field.label}</p>
                      <p class="text-xs text-bambu-gray-dark truncate">{field.key}</p>
                    </div>
                    <div class="flex items-center gap-2 flex-shrink-0">
                      {#if formattedVal}
                        <span
                          class="text-xs text-bambu-gray bg-bambu-dark px-2 py-0.5 rounded max-w-32 truncate"
                          title={formattedVal}
                        >
                          {formattedVal.slice(0, 20)}{formattedVal.length > 20 ? '...' : ''}
                        </span>
                      {/if}
                      <div
                        class="w-6 h-6 flex items-center justify-center rounded bg-bambu-dark-tertiary group-hover:bg-bambu-green/20 transition-colors"
                      >
                        <Plus
                          class="w-4 h-4 text-bambu-gray group-hover:text-bambu-green transition-colors"
                        />
                      </div>
                    </div>
                  </button>
                {/each}
                {#if filteredFields.filter((f) => !(f.key in settingsObj)).length === 0}
                  <p class="text-center text-bambu-gray py-4 text-sm">
                    {fieldSearch
                      ? t('profiles.presets.noMatchingFields')
                      : t('profiles.presets.allFieldsAdded')}
                  </p>
                {/if}
              </div>
              <div class="pt-3 mt-3 border-t border-bambu-dark-tertiary flex-shrink-0">
                {#if showCustomFieldInput}
                  <div class="flex gap-2">
                    <input
                      type="text"
                      value={customFieldKey}
                      oninput={(e) => (customFieldKey = e.currentTarget.value)}
                      onkeydown={(e) => e.key === 'Enter' && addCustomField()}
                      placeholder="custom_field_name"
                      class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white font-mono text-sm placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none"
                      {@attach (node) => {
                        node.focus();
                      }}
                    />
                    <Button size="sm" onclick={addCustomField} disabled={!customFieldKey.trim()}>
                      <Plus class="w-4 h-4" />
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onclick={() => {
                        showCustomFieldInput = false;
                        customFieldKey = '';
                      }}
                    >
                      <X class="w-4 h-4" />
                    </Button>
                  </div>
                {:else}
                  <button
                    onclick={() => (showCustomFieldInput = true)}
                    class="w-full flex items-center justify-center gap-2 p-2 text-sm text-bambu-gray hover:text-white border border-dashed border-bambu-dark-tertiary hover:border-bambu-gray-dark rounded-lg transition-colors"
                  >
                    <Plus class="w-4 h-4" />
                    {t('profiles.presets.addCustomField')}
                  </button>
                {/if}
              </div>
            </div>
            <div class="flex flex-col h-full overflow-hidden">
              <div class="flex items-center justify-between mb-3 flex-shrink-0">
                <h3 class="text-sm font-medium text-white">{t('profiles.presets.yourOverrides')}</h3>
                <span class="text-xs text-bambu-gray">
                  {t('profiles.templates.fieldsCount', {
                    count: Object.keys(settingsObj).filter((k) => k !== 'inherits').length,
                  })}
                </span>
              </div>
              <div class="flex-1 overflow-y-auto space-y-2 pr-2 min-h-0">
                {#each Object.entries(settingsObj).filter(([key]) => key !== 'inherits') as [key, value] (key)}{@const fieldDef =
                    dynamicFields.find((f) => f.key === key)}
                  <div class="p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
                    <div class="flex items-center justify-between mb-2">
                      <div>
                        <p class="text-sm font-medium text-white">{fieldDef?.label || key}</p>
                        <p class="text-xs text-bambu-gray-dark">{key}</p>
                      </div>
                      <button
                        onclick={() => updateField(key, undefined)}
                        class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors"
                      >
                        <X class="w-4 h-4" />
                      </button>
                    </div>
                    {#if fieldDef}{@render renderFieldInput(fieldDef)}{:else}
                      <input
                        type="text"
                        value={String(value)}
                        oninput={(e) => updateField(key, e.currentTarget.value)}
                        class="w-full px-3 py-1.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                      />
                    {/if}
                  </div>
                {/each}
                {#if Object.keys(settingsObj).filter((k) => k !== 'inherits').length === 0}
                  <div class="text-center py-8 text-bambu-gray">
                    <Sliders class="w-8 h-8 mx-auto mb-2 opacity-50" />
                    <p class="text-sm">{t('profiles.presets.noOverridesYet')}</p>
                    <p class="text-xs mt-1">{t('profiles.presets.clickFieldsToAdd')}</p>
                  </div>
                {/if}
              </div>
              {#if Object.keys(settingsObj).filter((k) => k !== 'inherits').length > 0}
                <div class="pt-3 mt-3 border-t border-bambu-dark-tertiary flex-shrink-0">
                  <button
                    onclick={() => {
                      showSaveTemplate = true;
                      activeTab = 'common';
                    }}
                    class="w-full flex items-center justify-center gap-2 p-2 text-sm text-bambu-gray hover:text-white border border-dashed border-bambu-dark-tertiary hover:border-bambu-gray-dark rounded-lg transition-colors"
                  >
                    <Save class="w-4 h-4" />
                    {t('profiles.presets.saveAsTemplate')}
                  </button>
                </div>
              {/if}
            </div>
          </div>
        {/if}
        {#if activeTab === 'json'}
          <div class="space-y-2">
            {#if jsonError}
              <div class="flex items-center gap-2 text-red-700 dark:text-red-400 text-sm">
                <AlertCircle class="w-4 h-4" />
                {jsonError}
              </div>
            {/if}
            <textarea
              aria-label="JSON"
              value={jsonText}
              oninput={(e) => handleJsonChange(e.currentTarget.value)}
              class={`w-full h-80 px-3 py-2 bg-bambu-dark border rounded-lg text-white text-xs font-mono focus:outline-none resize-none ${
                jsonError
                  ? 'border-red-500 focus:border-red-500'
                  : 'border-bambu-dark-tertiary focus:border-bambu-green'
              }`}
              spellcheck={false}></textarea>
            <p class="text-xs text-bambu-gray">{t('profiles.presets.jsonTip')}</p>
          </div>
        {/if}
      </div>
      <div class="p-4 border-t border-bambu-dark-tertiary flex gap-2">
        <Button variant="secondary" onclick={onClose} class="flex-1">{t('common.cancel')}</Button>
        <Button
          onclick={() => saveMutation.mutate()}
          disabled={saveMutation.isPending || !name.trim() || (!isEditMode && !baseId) || !!jsonError}
          class="flex-1"
        >
          {#if saveMutation.isPending}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            {#if isEditMode}
              <Save class="w-4 h-4" />
            {:else}
              <Plus class="w-4 h-4" />
            {/if}
          {/if}
          {isEditMode ? t('common.save') : initialData ? t('common.duplicate') : t('common.create')}
        </Button>
      </div>
    </CardContent>
  </Card>
</div>
