<script lang="ts">
  import {
    Settings2,
    Printer as PrinterIcon,
    Droplet,
    RefreshCw,
    Search,
    Plus,
    Clock,
    Layers,
    Filter,
    Sparkles,
    GitCompare,
    ArrowRight,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { formatRelativeTime } from '../../../utils/date';
  import {
    type SlicerSetting,
    type SlicerSettingsResponse,
    type Printer,
    type Permission,
  } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { queryClient } from '../inventory/query.svelte';
  import { type TFunction, type PresetType, extractMetadata, isUserPreset } from './profiles';
  import Button from '../../Button.svelte';
  import FilterDropdown from './FilterDropdown.svelte';
  import PresetListItem from './PresetListItem.svelte';
  import PresetDetailModal from './PresetDetailModal.svelte';
  import TemplatesModal from './TemplatesModal.svelte';
  import DiffModal from './DiffModal.svelte';
  import CreatePresetModal from './CreatePresetModal.svelte';
  let {
    settings,
    lastSyncTime,
    onRefresh,
    isRefreshing,
    printers,
    hasPermission,
    t,
  }: {
    settings: SlicerSettingsResponse;
    lastSyncTime?: Date;
    onRefresh: () => void;
    isRefreshing: boolean;
    printers: Printer[];
    hasPermission: (permission: Permission) => boolean;
    t: TFunction;
  } = $props();
  let searchQuery = $state('');
  let filterType = $state<PresetType>('all');
  let filterOwner = $state<'all' | 'custom' | 'builtin'>('all');
  let filterPrinter = $state('all');
  let filterNozzle = $state('all');
  let filterFilament = $state('all');
  let filterLayerHeight = $state('all');
  let selectedSetting = $state<SlicerSetting | null>(null);
  let showCreateModal = $state(false);
  let showTemplatesModal = $state(false);
  let duplicateData = $state<{
    type: string;
    name: string;
    base_id: string;
    setting: Record<string, unknown>;
  } | null>(null);
  let editData = $state<{
    type: string;
    name: string;
    base_id: string;
    setting: Record<string, unknown>;
    setting_id: string;
  } | null>(null);
  let templateData = $state<{ type: string; setting: Record<string, unknown> } | null>(null);
  // Compare mode state
  let compareMode = $state(false);
  let compareSelection = $state<[SlicerSetting | null, SlicerSetting | null]>([null, null]);
  let showCompareModal = $state(false);
  let comparePresets = $state<[Record<string, unknown>, Record<string, unknown>] | null>(null);
  // Combine all presets with metadata
  const allPresetsWithMeta = $derived.by(() => {
    const combined = [
      ...settings.filament.map((s) => ({ ...s, type: 'filament' as const })),
      ...settings.printer.map((s) => ({ ...s, type: 'printer' as const })),
      ...settings.process.map((s) => ({ ...s, type: 'process' as const })),
    ];
    return combined.map((s) => ({ ...s, meta: extractMetadata(s.name) }));
  });
  // Extract unique filter values (use configured printers from API)
  const filterOptions = $derived.by(() => {
    const nozzles = new Set<string>();
    const filaments = new Set<string>();
    const layerHeights = new Set<string>();

    allPresetsWithMeta.forEach((p) => {
      if (p.meta.nozzle) nozzles.add(p.meta.nozzle);
      if (p.meta.filamentType) filaments.add(p.meta.filamentType);
      if (p.meta.layerHeight) layerHeights.add(p.meta.layerHeight);
    });

    return {
      printers: printers.map((p) => ({ id: p.id.toString(), name: p.name })),
      nozzles: Array.from(nozzles).sort((a, b) => parseFloat(a) - parseFloat(b)),
      filaments: Array.from(filaments).sort(),
      layerHeights: Array.from(layerHeights).sort((a, b) => parseFloat(a) - parseFloat(b)),
    };
  });
  // Get selected printer's model for filtering
  const selectedPrinterModel = $derived.by(() => {
    if (filterPrinter === 'all') return null;
    const printer = printers.find((p) => p.id.toString() === filterPrinter);
    return printer?.model || null;
  });
  // Apply filters
  const filteredPresets = $derived.by(() => {
    return allPresetsWithMeta
      .filter((s) => filterType === 'all' || s.type === filterType)
      .filter((s) => {
        if (filterOwner === 'all') return true;
        const isCustom = isUserPreset(s.setting_id);
        return filterOwner === 'custom' ? isCustom : !isCustom;
      })
      .filter((s) => {
        if (filterPrinter === 'all' || !selectedPrinterModel) return true;
        // Match preset's printer model to configured printer's model
        const presetPrinter = s.meta.printer?.toLowerCase() || '';
        const configuredModel = selectedPrinterModel.toLowerCase();
        return presetPrinter.includes(configuredModel) || configuredModel.includes(presetPrinter);
      })
      .filter((s) => filterNozzle === 'all' || s.meta.nozzle === filterNozzle)
      .filter((s) => filterFilament === 'all' || s.meta.filamentType === filterFilament)
      .filter((s) => filterLayerHeight === 'all' || s.meta.layerHeight === filterLayerHeight)
      .filter((s) => searchQuery === '' || s.name.toLowerCase().includes(searchQuery.toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name));
  });
  // Handle click on preset in compare mode
  const handlePresetClick = (preset: SlicerSetting) => {
    if (compareMode) {
      // In compare mode, toggle selection
      const isFirst = compareSelection[0]?.setting_id === preset.setting_id;
      const isSecond = compareSelection[1]?.setting_id === preset.setting_id;

      if (isFirst) {
        // Deselect first
        compareSelection = [compareSelection[1], null];
      } else if (isSecond) {
        // Deselect second
        compareSelection = [compareSelection[0], null];
      } else if (!compareSelection[0]) {
        // Select as first
        compareSelection = [preset, null];
      } else if (!compareSelection[1]) {
        // Check type match - only allow same type
        if (compareSelection[0].type !== preset.type) {
          return; // Don't allow selecting different types
        }
        // Select as second
        compareSelection = [compareSelection[0], preset];
      } else {
        // Both selected, replace second (must match first's type)
        if (compareSelection[0].type !== preset.type) {
          return;
        }
        compareSelection = [compareSelection[0], preset];
      }
    } else {
      // Normal mode, open detail
      selectedSetting = preset;
    }
  };
  // Check if preset is selected for comparison
  const getCompareIndex = (preset: SlicerSetting): number | undefined => {
    if (compareSelection[0]?.setting_id === preset.setting_id) return 0;
    if (compareSelection[1]?.setting_id === preset.setting_id) return 1;
    return undefined;
  };
  const handleDuplicate = async (setting: SlicerSetting) => {
    try {
      // Always fetch fresh data (bypass cache)
      const detail = await api.getCloudSettingDetail(setting.setting_id);

      const apiType = setting.type === 'process' ? 'print' : setting.type;
      duplicateData = {
        type: apiType,
        name: setting.name,
        base_id: detail.base_id || 'GFSA00',
        setting: detail.setting || {},
      };
      selectedSetting = null;
    } catch (error) {
      showToast(error instanceof Error ? error.message : t('profiles.presets.failedToLoadDetails'), 'error');
    }
  };
  const handleEdit = async (setting: SlicerSetting) => {
    try {
      // Clear any cached data first
      queryClient.removeQueries({ queryKey: ['cloudSettingDetail', setting.setting_id] });

      // Always fetch fresh data (bypass cache)
      const detail = await api.getCloudSettingDetail(setting.setting_id);

      const apiType = setting.type === 'process' ? 'print' : setting.type;
      editData = {
        type: apiType,
        name: setting.name,
        base_id: detail.base_id || 'GFSA00',
        setting: detail.setting || {},
        setting_id: setting.setting_id,
      };
      selectedSetting = null;
    } catch (error) {
      showToast(error instanceof Error ? error.message : t('profiles.presets.failedToLoadDetails'), 'error');
    }
  };
  const clearFilters = () => {
    filterType = 'all';
    filterOwner = 'all';
    filterPrinter = 'all';
    filterNozzle = 'all';
    filterFilament = 'all';
    filterLayerHeight = 'all';
    searchQuery = '';
  };
  const hasActiveFilters = $derived(
    filterType !== 'all' ||
      filterOwner !== 'all' ||
      filterPrinter !== 'all' ||
      filterNozzle !== 'all' ||
      filterFilament !== 'all' ||
      filterLayerHeight !== 'all' ||
      searchQuery !== '',
  );
  const totalCount = $derived(settings.filament.length + settings.printer.length + settings.process.length);
</script>

<div class="space-y-4 mb-6">
  <div class="flex flex-col sm:flex-row gap-3">
    <div class="relative flex-1">
      <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
      <input
        type="text"
        value={searchQuery}
        oninput={(e) => (searchQuery = e.currentTarget.value)}
        placeholder={t('profiles.cloudView.searchPlaceholder')}
        class="w-full pl-10 pr-4 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none"
      />
    </div>
    <div class="flex gap-2 max-[550px]:flex-wrap max-[550px]:items-center">
      <Button
        variant={compareMode ? 'primary' : 'secondary'}
        onclick={() => {
          if (compareMode) {
            compareMode = false;
            compareSelection = [null, null];
          } else {
            compareMode = true;
          }
        }}
      >
        <GitCompare class="w-4 h-4" />
        {compareMode ? t('common.cancel') : t('profiles.presets.compare')}
      </Button>
      <Button
        variant="secondary"
        onclick={() => (showTemplatesModal = true)}
        disabled={!hasPermission('cloud:auth')}
        title={!hasPermission('cloud:auth') ? t('profiles.cloudView.noTemplatesPermission') : undefined}
      >
        <Sparkles class="w-4 h-4" />
        {t('profiles.cloudView.templates')}
      </Button>
      <Button
        variant="secondary"
        onclick={onRefresh}
        disabled={isRefreshing || !hasPermission('cloud:auth')}
        title={!hasPermission('cloud:auth') ? t('profiles.cloudView.noRefreshPermission') : undefined}
      >
        <RefreshCw class={`w-4 h-4 ${isRefreshing ? 'animate-spin' : ''}`} />
        {t('profiles.cloudView.refresh')}
      </Button>
      <Button
        onclick={() => (showCreateModal = true)}
        disabled={!hasPermission('cloud:auth')}
        title={!hasPermission('cloud:auth') ? t('profiles.cloudView.noCreatePermission') : undefined}
      >
        <Plus class="w-4 h-4" />
        {t('profiles.cloudView.newPreset')}
      </Button>
    </div>
  </div>
  <div class="flex flex-wrap items-center gap-2">
    <Filter class="w-4 h-4 text-bambu-gray" />
    <FilterDropdown
      label={t('profiles.cloudView.filters.type')}
      value={filterType}
      options={[
        { value: 'all', label: t('profiles.cloudView.filters.all'), count: totalCount },
        {
          value: 'filament',
          label: t('profiles.cloudView.filters.filament'),
          count: settings.filament.length,
        },
        { value: 'printer', label: t('profiles.cloudView.filters.printer'), count: settings.printer.length },
        { value: 'process', label: t('profiles.cloudView.filters.process'), count: settings.process.length },
      ]}
      onChange={(v) => (filterType = v as PresetType)}
    />
    <FilterDropdown
      label={t('profiles.cloudView.filters.owner')}
      value={filterOwner}
      options={[
        { value: 'all', label: t('profiles.cloudView.filters.all') },
        { value: 'custom', label: t('profiles.cloudView.filters.myPresets') },
        { value: 'builtin', label: t('profiles.cloudView.filters.builtIn') },
      ]}
      onChange={(v) => (filterOwner = v as 'all' | 'custom' | 'builtin')}
    />
    {#if filterOptions.printers.length > 0}
      <FilterDropdown
        label={t('profiles.cloudView.filters.printer')}
        value={filterPrinter}
        options={[
          { value: 'all', label: t('profiles.cloudView.filters.all') },
          ...filterOptions.printers.map((p) => ({ value: p.id, label: p.name })),
        ]}
        onChange={(next) => {
          filterPrinter = next;
        }}
      />
    {/if}
    {#if filterOptions.nozzles.length > 0}
      <FilterDropdown
        label={t('profiles.cloudView.filters.nozzle')}
        value={filterNozzle}
        options={[
          { value: 'all', label: t('profiles.cloudView.filters.all') },
          ...filterOptions.nozzles.map((n) => ({ value: n, label: n })),
        ]}
        onChange={(next) => {
          filterNozzle = next;
        }}
      />
    {/if}
    {#if filterOptions.filaments.length > 0 && (filterType === 'all' || filterType === 'filament')}
      <FilterDropdown
        label={t('profiles.cloudView.filters.filament')}
        value={filterFilament}
        options={[
          { value: 'all', label: t('profiles.cloudView.filters.all') },
          ...filterOptions.filaments.map((f) => ({ value: f, label: f })),
        ]}
        onChange={(next) => {
          filterFilament = next;
        }}
      />
    {/if}
    {#if filterOptions.layerHeights.length > 0 && (filterType === 'all' || filterType === 'process')}
      <FilterDropdown
        label={t('profiles.cloudView.filters.layer')}
        value={filterLayerHeight}
        options={[
          { value: 'all', label: t('profiles.cloudView.filters.all') },
          ...filterOptions.layerHeights.map((l) => ({ value: l, label: l })),
        ]}
        onChange={(next) => {
          filterLayerHeight = next;
        }}
      />
    {/if}
    {#if hasActiveFilters}
      <button
        onclick={clearFilters}
        class="px-3 py-2 text-sm text-bambu-gray hover:text-white transition-colors"
      >
        {t('profiles.cloudView.clearFilters')}
      </button>
    {/if}
  </div>
</div>
{#if compareMode}
  <div class="mb-4 p-3 bg-blue-500/10 border border-blue-500/30 rounded-lg">
    <div class="flex items-center justify-between">
      <div class="flex items-center gap-4">
        <GitCompare class="w-5 h-5 text-blue-600 dark:text-blue-400" />
        <span class="text-white font-medium">{t('profiles.cloudView.compareMode')}</span>
        <span class="text-bambu-gray">
          {compareSelection[0]
            ? t('profiles.cloudView.selectAnotherPreset', { type: compareSelection[0].type })
            : t('profiles.cloudView.clickTwoPresets')}
        </span>
      </div>
      <div class="flex items-center gap-3">
        <div class="flex items-center gap-2">
          <span
            class={`px-2 py-1 text-sm rounded truncate max-w-[200px] ${compareSelection[0] ? 'bg-blue-500/30 text-blue-700 dark:text-blue-300' : 'bg-bambu-dark text-bambu-gray'}`}
          >
            {compareSelection[0] ? compareSelection[0].name : t('profiles.cloudView.selectFirst')}
          </span>
          <ArrowRight class="w-4 h-4 text-bambu-gray" />
          <span
            class={`px-2 py-1 text-sm rounded truncate max-w-[200px] ${compareSelection[1] ? 'bg-blue-500/30 text-blue-700 dark:text-blue-300' : 'bg-bambu-dark text-bambu-gray'}`}
          >
            {compareSelection[1] ? compareSelection[1].name : t('profiles.cloudView.selectSecond')}
          </span>
        </div>
        {#if compareSelection[0] && compareSelection[1]}
          <Button
            size="sm"
            onclick={async () => {
              try {
                const [left, right] = await Promise.all([
                  api.getCloudSettingDetail(compareSelection[0]!.setting_id),
                  api.getCloudSettingDetail(compareSelection[1]!.setting_id),
                ]);
                comparePresets = [
                  (left.setting || {}) as Record<string, unknown>,
                  (right.setting || {}) as Record<string, unknown>,
                ];
                showCompareModal = true;
              } catch {
                showToast(t('profiles.presets.failedToLoadDetails'), 'error');
              }
            }}
          >
            <GitCompare class="w-4 h-4" />
            {t('profiles.cloudView.compareNow')}
          </Button>
        {/if}
      </div>
    </div>
  </div>
{/if}
<div class="flex flex-wrap items-center gap-4 mb-4 text-sm text-bambu-gray">
  {#if lastSyncTime}
    <div class="flex items-center gap-1">
      <Clock class="w-3 h-3" />
      {t('profiles.cloudView.lastSynced')}
      {formatRelativeTime(lastSyncTime.toISOString(), 'system', t)}
    </div>
  {/if}
  <span>{t('profiles.cloudView.showingCount', { showing: filteredPresets.length, total: totalCount })}</span>
  <div class="flex items-center gap-1">
    <span class="w-1.5 h-1.5 rounded-full bg-bambu-green"></span>
    <span>= {t('profiles.presets.myPreset')}</span>
  </div>
</div>
{#if filteredPresets.length === 0}
  <div class="text-center py-16">
    <Layers class="w-12 h-12 text-bambu-gray-dark mx-auto mb-4" />
    <p class="text-bambu-gray">{t('profiles.cloudView.noPresetsFound')}</p>
    {#if hasActiveFilters}
      <button onclick={clearFilters} class="mt-2 text-sm text-bambu-green hover:text-bambu-green-light">
        {t('profiles.cloudView.clearFilters')}
      </button>
    {/if}
  </div>
{:else}
  <div class="grid grid-cols-1 md:grid-cols-3 gap-6">
    <div>
      <div class="flex items-center gap-2 mb-3 px-1">
        <Droplet class="w-4 h-4 text-amber-600 dark:text-amber-400" />
        <h3 class="text-sm font-medium text-bambu-gray">{t('profiles.cloudView.columns.filament')}</h3>
        <span class="text-xs text-bambu-gray-dark">
          ({filteredPresets.filter((p) => p.type === 'filament').length})
        </span>
      </div>
      <div class="space-y-1 max-h-[calc(100vh-320px)] overflow-y-auto pr-1">
        {#each filteredPresets.filter((p) => p.type === 'filament') as preset (preset.setting_id)}
          <PresetListItem
            setting={preset}
            onClick={() => handlePresetClick(preset)}
            onDuplicate={() => handleDuplicate(preset)}
            {compareMode}
            isCompareSelected={getCompareIndex(preset) !== undefined}
            compareIndex={getCompareIndex(preset)}
            compareDisabled={compareMode && !!compareSelection[0] && compareSelection[0].type !== preset.type}
            {t}
          />
        {/each}
        {#if filteredPresets.filter((p) => p.type === 'filament').length === 0}
          <p class="text-xs text-bambu-gray-dark px-3 py-2">{t('profiles.cloudView.noFilamentPresets')}</p>
        {/if}
      </div>
    </div>
    <div>
      <div class="flex items-center gap-2 mb-3 px-1">
        <Settings2 class="w-4 h-4 text-blue-600 dark:text-blue-400" />
        <h3 class="text-sm font-medium text-bambu-gray">{t('profiles.cloudView.columns.process')}</h3>
        <span class="text-xs text-bambu-gray-dark">
          ({filteredPresets.filter((p) => p.type === 'process').length})
        </span>
      </div>
      <div class="space-y-1 max-h-[calc(100vh-320px)] overflow-y-auto pr-1">
        {#each filteredPresets.filter((p) => p.type === 'process') as preset (preset.setting_id)}
          <PresetListItem
            setting={preset}
            onClick={() => handlePresetClick(preset)}
            onDuplicate={() => handleDuplicate(preset)}
            {compareMode}
            isCompareSelected={getCompareIndex(preset) !== undefined}
            compareIndex={getCompareIndex(preset)}
            compareDisabled={compareMode && !!compareSelection[0] && compareSelection[0].type !== preset.type}
            {t}
          />
        {/each}
        {#if filteredPresets.filter((p) => p.type === 'process').length === 0}
          <p class="text-xs text-bambu-gray-dark px-3 py-2">{t('profiles.cloudView.noProcessPresets')}</p>
        {/if}
      </div>
    </div>
    <div>
      <div class="flex items-center gap-2 mb-3 px-1">
        <PrinterIcon class="w-4 h-4 text-purple-600 dark:text-purple-400" />
        <h3 class="text-sm font-medium text-bambu-gray">{t('profiles.cloudView.columns.printer')}</h3>
        <span class="text-xs text-bambu-gray-dark">
          ({filteredPresets.filter((p) => p.type === 'printer').length})
        </span>
      </div>
      <div class="space-y-1 max-h-[calc(100vh-320px)] overflow-y-auto pr-1">
        {#each filteredPresets.filter((p) => p.type === 'printer') as preset (preset.setting_id)}
          <PresetListItem
            setting={preset}
            onClick={() => handlePresetClick(preset)}
            onDuplicate={() => handleDuplicate(preset)}
            {compareMode}
            isCompareSelected={getCompareIndex(preset) !== undefined}
            compareIndex={getCompareIndex(preset)}
            compareDisabled={compareMode && !!compareSelection[0] && compareSelection[0].type !== preset.type}
            {t}
          />
        {/each}
        {#if filteredPresets.filter((p) => p.type === 'printer').length === 0}
          <p class="text-xs text-bambu-gray-dark px-3 py-2">{t('profiles.cloudView.noPrinterPresets')}</p>
        {/if}
      </div>
    </div>
  </div>
{/if}
{#if selectedSetting}
  <PresetDetailModal
    setting={selectedSetting}
    onClose={() => (selectedSetting = null)}
    onDeleted={() => (selectedSetting = null)}
    onDuplicate={() => selectedSetting && handleDuplicate(selectedSetting)}
    onEdit={() => selectedSetting && handleEdit(selectedSetting)}
    {hasPermission}
    {t}
  />
{/if}
{#if showCreateModal || duplicateData || editData || templateData}
  <CreatePresetModal
    onClose={() => {
      showCreateModal = false;
      duplicateData = null;
      editData = null;
      templateData = null;
    }}
    initialData={editData ||
      duplicateData ||
      (templateData
        ? { type: templateData.type, name: '', base_id: '', setting: templateData.setting }
        : undefined)}
    allPresets={settings}
    {t}
  />
{/if}
{#if showTemplatesModal}
  <TemplatesModal
    onClose={() => (showTemplatesModal = false)}
    onApply={(template) => {
      templateData = { type: template.type, setting: template.settings };
      showTemplatesModal = false;
    }}
    {t}
  />
{/if}
{#if showCompareModal && comparePresets && compareSelection[0] && compareSelection[1]}
  <DiffModal
    onClose={() => {
      showCompareModal = false;
      comparePresets = null;
    }}
    leftPreset={comparePresets[0]}
    rightPreset={comparePresets[1]}
    leftLabel={compareSelection[0].name}
    rightLabel={compareSelection[1].name}
    {t}
  />
{/if}
