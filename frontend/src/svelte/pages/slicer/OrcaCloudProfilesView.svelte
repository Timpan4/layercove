<script lang="ts">
  import {
    Search,
    Filter,
    RefreshCw,
    Droplet,
    Settings2,
    Printer as PrinterIcon,
    Layers,
    Clock,
  } from '@lucide/svelte';
  import { type OrcaProfileMeta } from '../../../api/client';
  import { formatRelativeTime } from '../../../utils/date';
  import { type ProfileType, extractMetadata, type OrcaCloudProfilesViewProps } from './orcaProfiles';
  import Button from '../../Button.svelte';
  import FilterDropdown from './FilterDropdown.svelte';
  import PresetColumn from './PresetColumn.svelte';
  import OrcaPresetDetailModal from './OrcaPresetDetailModal.svelte';
  let { settings, scope, lastSyncTime, onRefresh, isRefreshing, t }: OrcaCloudProfilesViewProps = $props();
  let searchQuery = $state('');
  let filterType = $state<ProfileType>('all');
  let filterNozzle = $state('all');
  let filterFilament = $state('all');
  let filterLayerHeight = $state('all');
  let selectedSetting = $state<OrcaProfileMeta | null>(null);
  const allPresetsWithMeta = $derived.by(() => {
    const combined = [
      ...settings.filament.map((s) => ({ ...s, type: 'filament' as const })),
      ...settings.printer.map((s) => ({ ...s, type: 'printer' as const })),
      ...settings.process.map((s) => ({ ...s, type: 'process' as const })),
    ];
    return combined.map((s) => ({ ...s, meta: extractMetadata(s.name) }));
  });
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
      nozzles: Array.from(nozzles).sort((a, b) => parseFloat(a) - parseFloat(b)),
      filaments: Array.from(filaments).sort(),
      layerHeights: Array.from(layerHeights).sort((a, b) => parseFloat(a) - parseFloat(b)),
    };
  });
  const filteredPresets = $derived.by(() => {
    return allPresetsWithMeta
      .filter((s) => filterType === 'all' || s.type === filterType)
      .filter((s) => filterNozzle === 'all' || s.meta.nozzle === filterNozzle)
      .filter((s) => filterFilament === 'all' || s.meta.filamentType === filterFilament)
      .filter((s) => filterLayerHeight === 'all' || s.meta.layerHeight === filterLayerHeight)
      .filter((s) => searchQuery === '' || s.name.toLowerCase().includes(searchQuery.toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name));
  });
  const clearFilters = () => {
    filterType = 'all';
    filterNozzle = 'all';
    filterFilament = 'all';
    filterLayerHeight = 'all';
    searchQuery = '';
  };
  const hasActiveFilters = $derived(
    filterType !== 'all' ||
      filterNozzle !== 'all' ||
      filterFilament !== 'all' ||
      filterLayerHeight !== 'all' ||
      searchQuery !== '',
  );
  const totalCount = $derived(settings.filament.length + settings.printer.length + settings.process.length);
  const presetsByType = (type: ProfileType) => filteredPresets.filter((p) => p.type === type);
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
    <div class="flex gap-2">
      <Button variant="secondary" onclick={onRefresh} disabled={isRefreshing}>
        <RefreshCw class={`w-4 h-4 ${isRefreshing ? 'animate-spin' : ''}`} />
        {t('profiles.cloudView.refresh')}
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
      onChange={(v) => {
        filterType = v as ProfileType;
        if (v !== 'all' && v !== 'filament') filterFilament = 'all';
        if (v !== 'all' && v !== 'process') filterLayerHeight = 'all';
      }}
    />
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
  <p class="text-sm text-bambu-gray">{t('profiles.orcaCloud.printerFilterUnavailable')}</p>
</div>
<div class="flex flex-wrap items-center gap-4 mb-4 text-sm text-bambu-gray">
  {#if lastSyncTime}
    <div class="flex items-center gap-1">
      <Clock class="w-3 h-3" />
      {t('profiles.cloudView.lastSynced')}
      {formatRelativeTime(lastSyncTime.toISOString(), 'system', t)}
    </div>
  {/if}
  <span>{t('profiles.cloudView.showingCount', { showing: filteredPresets.length, total: totalCount })}</span>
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
    <PresetColumn
      title={t('profiles.cloudView.columns.filament')}
      presets={presetsByType('filament')}
      emptyText={t('profiles.cloudView.noFilamentPresets')}
      onSelect={(next) => {
        selectedSetting = next;
      }}
    >
      {#snippet icon()}
        <Droplet class="w-4 h-4 text-amber-600 dark:text-amber-400" />
      {/snippet}
    </PresetColumn>
    <PresetColumn
      title={t('profiles.cloudView.columns.process')}
      presets={presetsByType('process')}
      emptyText={t('profiles.cloudView.noProcessPresets')}
      onSelect={(next) => {
        selectedSetting = next;
      }}
    >
      {#snippet icon()}
        <Settings2 class="w-4 h-4 text-blue-600 dark:text-blue-400" />
      {/snippet}
    </PresetColumn>
    <PresetColumn
      title={t('profiles.cloudView.columns.printer')}
      presets={presetsByType('printer')}
      emptyText={t('profiles.cloudView.noPrinterPresets')}
      onSelect={(next) => {
        selectedSetting = next;
      }}
    >
      {#snippet icon()}
        <PrinterIcon class="w-4 h-4 text-purple-600 dark:text-purple-400" />
      {/snippet}
    </PresetColumn>
  </div>
{/if}
{#if selectedSetting}
  <OrcaPresetDetailModal {scope} setting={selectedSetting} onClose={() => (selectedSetting = null)} {t} />
{/if}
