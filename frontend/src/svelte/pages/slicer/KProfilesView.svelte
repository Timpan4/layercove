<script lang="ts">
  import {
    Gauge,
    Loader2,
    RefreshCw,
    Printer,
    Plus,
    X,
    AlertCircle,
    WifiOff,
    Trash2,
    Search,
    Download,
    Upload,
    CheckSquare,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type KProfile } from '../../../api/client';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { createQuery } from '../inventory/query.svelte';
  import {
    formatK,
    extractFilamentName,
    type ExtruderFilter,
    type FlowTypeFilter,
    type SortOption,
    STORAGE_KEYS,
  } from './kProfiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import KProfileCard from './KProfileCard.svelte';
  import KProfileModal from './KProfileModal.svelte';
  const filterId = $props.id();
  let selectedPrinter = $state<number | null>(null);
  let nozzleDiameter = $state(localStorage.getItem(STORAGE_KEYS.NOZZLE_DIAMETER) || '0.4');
  let editingProfile = $state<KProfile | null>(null);
  let showAddModal = $state(false);
  let copyingProfile = $state<KProfile | null>(null);
  let searchQuery = $state('');
  let extruderFilter = $state<ExtruderFilter>('all');
  let flowTypeFilter = $state<FlowTypeFilter>('all');
  const savedSort = localStorage.getItem(STORAGE_KEYS.SORT_OPTION);
  let sortOption = $state<SortOption>(
    savedSort === 'filament' || savedSort === 'k_value' ? savedSort : 'name',
  );
  // Bulk selection mode
  // Use composite key: `${slot_id}_${extruder_id}` since slot_id alone is not unique across extruders
  let selectionMode = $state(false);
  let selectedProfiles = $state<Set<string>>(new Set());
  let deletion = $state<{ printer: number; profiles: KProfile[] } | null>(null);
  let bulkDeleteInProgress = $state(false);
  const getProfileKey = (profile: KProfile) => `${profile.slot_id}_${profile.extruder_id}`;
  $effect(() => {
    void selectedPrinter;
    void nozzleDiameter;
    selectedProfiles = new Set();
  });
  // Save nozzle diameter to localStorage when it changes
  $effect(() => {
    localStorage.setItem(STORAGE_KEYS.NOZZLE_DIAMETER, nozzleDiameter);
  });
  // Save sort option to localStorage when it changes
  $effect(() => {
    localStorage.setItem(STORAGE_KEYS.SORT_OPTION, sortOption);
  });
  // Get available printers
  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers, isLoading: printersLoading } = $derived(printersQuery.current);
  const selectedPrinterData = $derived(printers?.find((p) => p.id === selectedPrinter));
  const supportsKProfiles = $derived(selectedPrinterData?.provider === 'bambu');
  // Get K-profiles for selected printer (filtered by nozzle diameter)
  const kprofilesQuery = createQuery(() => ({
    queryKey: ['kprofiles', selectedPrinter, nozzleDiameter],
    queryFn: () => api.getKProfiles(selectedPrinter!, nozzleDiameter),
    enabled: !!selectedPrinter && supportsKProfiles,
    retry: false,
    staleTime: 0, // Always consider data stale to ensure fresh fetch
    gcTime: 0, // Don't cache results
    refetchOnMount: 'always', // Always refetch when component mounts
  }));
  const {
    data: kprofiles,
    isLoading: kprofilesLoading,
    isFetching,
    error: kprofilesError,
    refetch: refetchProfiles,
  } = $derived(kprofilesQuery.current);
  // Also fetch 0.4mm profiles for the filament dropdown (most filaments are calibrated for 0.4mm)
  const allProfilesQuery = createQuery(() => ({
    queryKey: ['kprofiles', selectedPrinter, '0.4'],
    queryFn: () => api.getKProfiles(selectedPrinter!, '0.4'),
    enabled: !!selectedPrinter && supportsKProfiles,
    staleTime: 60000, // Cache for 1 minute
  }));
  const { data: allProfiles } = $derived(allProfilesQuery.current);
  // Fetch builtin filament names for accurate filament_id → name resolution
  const builtinFilamentsQuery = createQuery(() => ({
    queryKey: ['builtinFilaments'],
    queryFn: () => api.getBuiltinFilaments(),
    staleTime: 300000, // Cache for 5 minutes (static data)
  }));
  const { data: builtinFilaments } = $derived(builtinFilamentsQuery.current);
  // Fetch filament_id → name mapping for user cloud presets (P* IDs)
  const filamentIdMapQuery = createQuery(() => ({
    queryKey: ['filamentIdMap'],
    queryFn: () => api.getFilamentIdMap(),
    staleTime: 300000, // Cache for 5 minutes
  }));
  const { data: filamentIdMap } = $derived(filamentIdMapQuery.current);
  // Fetch K-profile notes (stored locally)
  const notesDataQuery = createQuery(() => ({
    queryKey: ['kprofile-notes', selectedPrinter],
    queryFn: () => api.getKProfileNotes(selectedPrinter!),
    enabled: !!selectedPrinter && supportsKProfiles,
    staleTime: 30000, // Cache for 30 seconds
  }));
  const { data: notesData, refetch: refetchNotes } = $derived(notesDataQuery.current);
  // Check if error is due to printer not being connected
  const isOfflineError = $derived(kprofilesError?.message?.includes('not connected'));
  // Auto-select first connected printer
  $effect(() => {
    if (!selectedPrinter && printers && printers.length > 0) {
      const activePrinter = printers.find((p) => p.is_active);
      if (activePrinter) {
        selectedPrinter = activePrinter.id;
      }
    }
  });
  // Get connected printers for display
  const connectedPrinters = $derived(printers?.filter((p) => p.is_active) || []);
  // Build filament lookup for name resolution (builtin + user cloud presets)
  const builtinFilamentMap = $derived.by(() => {
    const map = new Map<string, string>();
    if (builtinFilaments) {
      for (const bf of builtinFilaments) {
        map.set(bf.filament_id, bf.name);
      }
    }
    // Also add user cloud presets (P* filament_ids resolved from cloud details)
    if (filamentIdMap) {
      for (const [fid, name] of Object.entries(filamentIdMap)) {
        if (!map.has(fid)) {
          map.set(fid, name);
        }
      }
    }
    return map;
  });
  // Enriched builtin filaments array (builtin + cloud presets merged)
  // Pass this to modals so they have the full filament name lookup
  const enrichedBuiltinFilaments = $derived.by(() => {
    return Array.from(builtinFilamentMap.entries()).map(([fid, name]) => ({
      filament_id: fid,
      name,
    }));
  });
  // Resolve filament name: builtin table first, then extract from profile name
  const resolveFilamentName = (profile: KProfile) => {
    return builtinFilamentMap.get(profile.filament_id) || extractFilamentName(profile.name);
  };
  // Filter and sort profiles
  // Note: nozzle diameter filtering is done server-side via MQTT request
  const filteredProfiles = $derived.by(() => {
    if (!kprofiles?.profiles) return [];

    const filtered = kprofiles.profiles.filter((p) => {
      // Search filter - match name or filament_id (case-insensitive)
      const query = searchQuery.toLowerCase();
      const matchesSearch =
        !query || p.name.toLowerCase().includes(query) || p.filament_id.toLowerCase().includes(query);

      // Extruder filter
      const matchesExtruder =
        extruderFilter === 'all' ||
        (extruderFilter === 'left' && p.extruder_id === 1) ||
        (extruderFilter === 'right' && p.extruder_id === 0);

      // Flow type filter (HH = High Flow, HS = Standard)
      const matchesFlowType =
        flowTypeFilter === 'all' ||
        (flowTypeFilter === 'hf' && p.nozzle_id.startsWith('HH')) ||
        (flowTypeFilter === 's' && p.nozzle_id.startsWith('HS'));

      return matchesSearch && matchesExtruder && matchesFlowType;
    });

    // Sort profiles
    return filtered.sort((a, b) => {
      switch (sortOption) {
        case 'k_value':
          return parseFloat(a.k_value) - parseFloat(b.k_value);
        case 'filament':
          return resolveFilamentName(a).localeCompare(resolveFilamentName(b));
        case 'name':
        default:
          return a.name.localeCompare(b.name);
      }
    });
  });
  // Check if selected printer is dual-nozzle (auto-detected from MQTT temperature data)
  const isDualNozzle = $derived(selectedPrinterData?.nozzle_count === 2);
  // Keyboard shortcuts
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (!supportsKProfiles) return;
      // Don't trigger shortcuts when typing in input fields
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement
      ) {
        return;
      }
      // Don't trigger when modal is open
      if (editingProfile || showAddModal || copyingProfile) {
        return;
      }

      if (e.key === 'r' || e.key === 'R') {
        e.preventDefault();
        refetchProfiles();
      } else if (e.key === 'n' || e.key === 'N') {
        e.preventDefault();
        showAddModal = true;
      } else if (e.key === 'Escape' && selectionMode) {
        e.preventDefault();
        selectionMode = false;
        selectedProfiles = new Set();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
  // Export profiles to JSON file
  const handleExport = () => {
    if (!kprofiles?.profiles || kprofiles.profiles.length === 0) {
      showToast($t('kProfiles.toast.noProfilesToExport'), 'error');
      return;
    }

    const exportData = {
      version: 1,
      exported_at: new Date().toISOString(),
      printer: selectedPrinterData?.name || 'Unknown',
      nozzle_diameter: nozzleDiameter,
      profiles: kprofiles.profiles.map((p) => ({
        name: p.name,
        k_value: p.k_value,
        filament_id: p.filament_id,
        nozzle_id: p.nozzle_id,
        nozzle_diameter: p.nozzle_diameter,
        extruder_id: p.extruder_id,
      })),
    };

    const blob = new Blob([JSON.stringify(exportData, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `kprofiles_${selectedPrinterData?.name || 'printer'}_${nozzleDiameter}mm_${new Date().toISOString().split('T')[0]}.json`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    showToast($t('kProfiles.toast.exportedProfiles', { count: kprofiles.profiles.length }));
  };
  // Import profiles from JSON file
  const handleImport = () => {
    if (selectedPrinter == null) return;
    const printer = selectedPrinter;
    const diameter = nozzleDiameter;
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = '.json';
    input.onchange = async (e) => {
      const file = (e.target as HTMLInputElement).files?.[0];
      if (!file) return;

      try {
        const text = await file.text();
        const data = JSON.parse(text);

        if (!data.profiles || !Array.isArray(data.profiles)) {
          showToast($t('kProfiles.toast.invalidFileFormat'), 'error');
          return;
        }

        // Import profiles one by one
        let imported = 0;
        for (const p of data.profiles) {
          const value = formatK(p?.k_value);
          if (!p?.name || value === null || !p.filament_id) continue;

          try {
            await api.setKProfile(printer, {
              name: p.name,
              k_value: value,
              filament_id: p.filament_id,
              nozzle_id: p.nozzle_id || `HH00-${diameter}`,
              nozzle_diameter: p.nozzle_diameter || diameter,
              extruder_id: p.extruder_id ?? 0,
            });
            imported++;
            // Small delay between imports
            await new Promise((resolve) => setTimeout(resolve, 500));
          } catch (err) {
            console.error('Failed to import profile:', p.name, err);
          }
        }

        showToast($t('kProfiles.toast.importedProfiles', { count: imported, total: data.profiles.length }));
        refetchProfiles();
      } catch (err) {
        console.error('Import error:', err);
        showToast($t('kProfiles.toast.failedToParseImport'), 'error');
      }
    };
    input.click();
  };
  // Toggle profile selection using composite key
  const toggleProfileSelection = (profileKey: string) => {
    const next = new Set(selectedProfiles);
    if (next.has(profileKey)) next.delete(profileKey);
    else next.add(profileKey);
    selectedProfiles = next;
  };
  // Select all visible profiles
  const selectAllProfiles = () => {
    selectedProfiles = new Set(filteredProfiles.map((p) => getProfileKey(p)));
  };
  // Delete selected profiles
  const handleBulkDelete = () => {
    if (selectedPrinter == null) return;
    const profiles = filteredProfiles.filter((p) => selectedProfiles.has(getProfileKey(p)));
    if (profiles.length) deletion = { printer: selectedPrinter, profiles };
  };
  // Execute the actual bulk delete
  const executeBulkDelete = async () => {
    if (!deletion || bulkDeleteInProgress) return;
    const { printer, profiles: profilesToDelete } = deletion;
    bulkDeleteInProgress = true;

    let deleted = 0;
    for (const profile of profilesToDelete) {
      try {
        await api.deleteKProfile(printer, {
          slot_id: profile.slot_id,
          extruder_id: profile.extruder_id,
          nozzle_id: profile.nozzle_id,
          nozzle_diameter: profile.nozzle_diameter,
          filament_id: profile.filament_id,
          setting_id: profile.setting_id,
        });
        deleted++;
        // Small delay between deletes
        await new Promise((resolve) => setTimeout(resolve, 300));
      } catch (err) {
        console.error('Failed to delete profile:', profile.name, err);
      }
    }

    showToast($t('kProfiles.toast.profilesDeleted', { count: deleted }));
    bulkDeleteInProgress = false;
    deletion = null;
    selectionMode = false;
    selectedProfiles = new Set();
    refetchProfiles();
  };
  // Generate possible keys for a profile (for notes lookup)
  // Returns array of keys to check: setting_id, slot-based, name-based
  const getProfileKeys = (profile: KProfile): string[] => {
    const keys: string[] = [];
    if (profile.setting_id) {
      keys.push(profile.setting_id);
    }
    // Slot-based key (for profiles without setting_id)
    keys.push(`slot_${profile.slot_id}_${profile.filament_id}_${profile.extruder_id}`);
    // Name-based key (for newly created profiles)
    keys.push(`name_${profile.name}_${profile.filament_id}`);
    return keys;
  };
  // Save note for a profile
  const handleSaveNote = async (profileKey: string, noteText: string) => {
    if (!selectedPrinter) return;
    try {
      await api.setKProfileNote(selectedPrinter, profileKey, noteText);
      refetchNotes();
    } catch (err) {
      console.error('Failed to save note:', err);
      showToast($t('kProfiles.toast.failedToSaveNote'), 'error');
    }
  };
  // Get note for a profile (checks all possible keys)
  // Returns { note, key } so we know which key the note was stored under
  const getNoteWithKey = (profile: KProfile): { note: string; key: string | null } => {
    if (!notesData?.notes) return { note: '', key: null };
    const keys = getProfileKeys(profile);
    for (const key of keys) {
      if (notesData.notes[key]) {
        return { note: notesData.notes[key], key };
      }
    }
    return { note: '', key: null };
  };
  // Simple getter for display purposes
  const getNote = (profile: KProfile) => {
    return getNoteWithKey(profile).note;
  };
</script>

{#if printersLoading}
  <div class="flex justify-center py-12"><Loader2 class="w-8 h-8 text-bambu-green animate-spin" /></div>
{:else}
  {#if !printers || printers.length === 0}
    <Card>
      <CardContent className="py-12 text-center">
        <AlertCircle class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
        <h3 class="text-lg font-semibold text-white mb-2">{$t('kProfiles.noPrintersConfigured')}</h3>
        <p class="text-bambu-gray">{$t('kProfiles.addPrinterInSettings')}</p>
      </CardContent>
    </Card>
  {:else}
    {#if connectedPrinters.length === 0}
      <Card>
        <CardContent className="py-12 text-center">
          <Printer class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
          <h3 class="text-lg font-semibold text-white mb-2">{$t('kProfiles.noActivePrinters')}</h3>
          <p class="text-bambu-gray">{$t('kProfiles.enablePrinterConnection')}</p>
        </CardContent>
      </Card>
    {:else}
      {#if supportsKProfiles && isFetching && !kprofilesLoading}
        <div class="fixed inset-0 bg-black/50 flex flex-col items-center justify-center z-40">
          <Loader2 class="w-10 h-10 text-bambu-green animate-spin mb-3" />
          <p class="text-white font-medium">{$t('kProfiles.loadingProfiles')}</p>
        </div>
      {/if}
      <div class="flex flex-wrap gap-4 mb-6">
        <div class="flex-1 min-w-48">
          <label for={`${filterId}-printer`} class="block text-sm text-bambu-gray mb-1">
            {$t('kProfiles.printer')}
          </label>
          <select
            id={`${filterId}-printer`}
            value={selectedPrinter || ''}
            onchange={(e) => (selectedPrinter = parseInt(e.currentTarget.value))}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          >
            {#each connectedPrinters as printer (printer.id)}
              <option value={printer.id}> {printer.name} </option>
            {/each}
          </select>
        </div>
        {#if supportsKProfiles}
          <div class="w-32">
            <label for={`${filterId}-nozzle`} class="block text-sm text-bambu-gray mb-1">
              {$t('kProfiles.nozzle')}
            </label>
            <select
              id={`${filterId}-nozzle`}
              value={nozzleDiameter}
              onchange={(e) => (nozzleDiameter = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="0.2">0.2mm</option> <option value="0.4">0.4mm</option>
              <option value="0.6">0.6mm</option> <option value="0.8">0.8mm</option>
            </select>
          </div>
          <div class="flex items-end gap-2">
            <Button
              variant="secondary"
              onclick={() => refetchProfiles()}
              disabled={isFetching || !hasPermission('kprofiles:read')}
              title={!hasPermission('kprofiles:read') ? $t('kProfiles.permission.noRead') : undefined}
            >
              <RefreshCw class={`w-4 h-4 ${isFetching ? 'animate-spin' : ''}`} />
              {$t('kProfiles.refresh')}
            </Button>
            <Button
              onclick={() => (showAddModal = true)}
              disabled={!hasPermission('kprofiles:create')}
              title={!hasPermission('kprofiles:create') ? $t('kProfiles.permission.noCreate') : undefined}
            >
              <Plus class="w-4 h-4" />
              {$t('kProfiles.addProfile')}
            </Button>
          </div>
        {/if}
      </div>
      {#if !supportsKProfiles}
        <Card>
          <CardContent className="py-12 text-center">
            <Gauge class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
            <h3 class="text-lg font-semibold text-white mb-2">{$t('kProfiles.unsupportedPrinter')}</h3>
            <p class="text-bambu-gray">{$t('kProfiles.unsupportedPrinterDesc')}</p>
          </CardContent>
        </Card>
      {:else}
        <div class="flex flex-wrap gap-4 mb-4">
          <div class="flex-1 min-w-48 relative">
            <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              type="text"
              value={searchQuery}
              oninput={(e) => (searchQuery = e.currentTarget.value)}
              placeholder={$t('kProfiles.searchPlaceholder')}
              class="w-full pl-10 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
            />
          </div>
          {#if isDualNozzle}
            <div class="w-36">
              <select
                value={extruderFilter}
                onchange={(e) => (extruderFilter = e.currentTarget.value as ExtruderFilter)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              >
                <option value="all">{$t('kProfiles.allExtruders')}</option>
                <option value="left">{$t('kProfiles.leftOnly')}</option>
                <option value="right">{$t('kProfiles.rightOnly')}</option>
              </select>
            </div>
          {/if}
          <div class="w-32">
            <select
              value={flowTypeFilter}
              onchange={(e) => (flowTypeFilter = e.currentTarget.value as FlowTypeFilter)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="all">{$t('kProfiles.allFlow')}</option>
              <option value="hf">{$t('kProfiles.hfOnly')}</option>
              <option value="s">{$t('kProfiles.sOnly')}</option>
            </select>
          </div>
          <div class="w-32">
            <select
              value={sortOption}
              onchange={(e) => (sortOption = e.currentTarget.value as SortOption)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="name">{$t('kProfiles.sortName')}</option>
              <option value="k_value">{$t('kProfiles.sortKValue')}</option>
              <option value="filament">{$t('kProfiles.sortFilament')}</option>
            </select>
          </div>
        </div>
        <div class="flex flex-wrap gap-2 mb-6">
          <Button
            variant="secondary"
            onclick={handleExport}
            disabled={!kprofiles?.profiles?.length || !hasPermission('kprofiles:read')}
            title={!hasPermission('kprofiles:read') ? $t('kProfiles.permission.noExport') : undefined}
          >
            <Download class="w-4 h-4" />
            {$t('kProfiles.export')}
          </Button>
          <Button
            variant="secondary"
            onclick={handleImport}
            disabled={!hasPermission('kprofiles:create')}
            title={!hasPermission('kprofiles:create') ? $t('kProfiles.permission.noImport') : undefined}
          >
            <Upload class="w-4 h-4" />
            {$t('kProfiles.import')}
          </Button>
          <div class="flex-1"></div>
          {#if selectionMode}
            <Button variant="secondary" onclick={selectAllProfiles}>
              <CheckSquare class="w-4 h-4" />
              {$t('kProfiles.selectAll')}
            </Button>
            <Button
              variant="secondary"
              onclick={handleBulkDelete}
              disabled={selectedProfiles.size === 0 || !hasPermission('kprofiles:delete')}
              class="text-red-500 hover:bg-red-500/10"
              title={!hasPermission('kprofiles:delete') ? $t('kProfiles.permission.noDelete') : undefined}
            >
              <Trash2 class="w-4 h-4" />
              {$t('kProfiles.delete')} ({selectedProfiles.size})
            </Button>
            <Button
              variant="secondary"
              onclick={() => {
                selectionMode = false;
                selectedProfiles = new Set();
              }}
            >
              <X class="w-4 h-4" />
              {$t('common.cancel')}
            </Button>
          {:else}
            <Button
              variant="secondary"
              onclick={() => (selectionMode = true)}
              disabled={!filteredProfiles.length || !hasPermission('kprofiles:delete')}
              title={!hasPermission('kprofiles:delete') ? $t('kProfiles.permission.noDelete') : undefined}
            >
              <CheckSquare class="w-4 h-4" />
              {$t('kProfiles.select')}
            </Button>
          {/if}
        </div>
        {#if kprofilesLoading}
          <div class="flex justify-center py-12">
            <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
          </div>
        {:else}
          {#if isOfflineError}
            <Card>
              <CardContent className="py-12 text-center">
                <WifiOff class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
                <h3 class="text-lg font-semibold text-white mb-2">{$t('kProfiles.printerOffline')}</h3>
                <p class="text-bambu-gray mb-4">{$t('kProfiles.printerOfflineDesc')}</p>
                <Button variant="secondary" onclick={() => refetchProfiles()}>
                  <RefreshCw class="w-4 h-4" />
                  {$t('common.refresh')}
                </Button>
              </CardContent>
            </Card>
          {:else}
            {#if filteredProfiles.length > 0}{#if isDualNozzle}
                <div class="grid grid-cols-2 gap-4">
                  <div>
                    <h3 class="text-sm font-medium text-bambu-gray mb-2 px-1">
                      {$t('kProfiles.leftExtruder')}
                    </h3>
                    <div class="space-y-1">
                      {#each filteredProfiles.filter((p) => p.extruder_id === 1) as profile (getProfileKey(profile))}
                        <KProfileCard
                          {profile}
                          onEdit={() => (editingProfile = profile)}
                          onCopy={() => (copyingProfile = profile)}
                          {selectionMode}
                          isSelected={selectedProfiles.has(getProfileKey(profile))}
                          onToggleSelect={() => toggleProfileSelection(getProfileKey(profile))}
                          note={getNote(profile)}
                        />
                      {/each}
                    </div>
                  </div>
                  <div>
                    <h3 class="text-sm font-medium text-bambu-gray mb-2 px-1">
                      {$t('kProfiles.rightExtruder')}
                    </h3>
                    <div class="space-y-1">
                      {#each filteredProfiles.filter((p) => p.extruder_id === 0) as profile (getProfileKey(profile))}
                        <KProfileCard
                          {profile}
                          onEdit={() => (editingProfile = profile)}
                          onCopy={() => (copyingProfile = profile)}
                          {selectionMode}
                          isSelected={selectedProfiles.has(getProfileKey(profile))}
                          onToggleSelect={() => toggleProfileSelection(getProfileKey(profile))}
                          note={getNote(profile)}
                        />
                      {/each}
                    </div>
                  </div>
                </div>
              {:else}
                <div class="space-y-1">
                  {#each filteredProfiles as profile (getProfileKey(profile))}
                    <KProfileCard
                      {profile}
                      onEdit={() => (editingProfile = profile)}
                      onCopy={() => (copyingProfile = profile)}
                      {selectionMode}
                      isSelected={selectedProfiles.has(getProfileKey(profile))}
                      onToggleSelect={() => toggleProfileSelection(getProfileKey(profile))}
                      note={getNote(profile)}
                    />
                  {/each}
                </div>
              {/if}
            {:else}
              {#if searchQuery || extruderFilter !== 'all' || flowTypeFilter !== 'all'}
                <Card>
                  <CardContent className="py-12 text-center">
                    <Search class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
                    <h3 class="text-lg font-semibold text-white mb-2">
                      {$t('kProfiles.noMatchingProfiles')}
                    </h3>
                    <p class="text-bambu-gray">{$t('kProfiles.noMatchingProfilesDesc')}</p>
                  </CardContent>
                </Card>
              {:else}
                <Card>
                  <CardContent className="py-12 text-center">
                    <Gauge class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
                    <h3 class="text-lg font-semibold text-white mb-2">{$t('kProfiles.noKProfiles')}</h3>
                    <p class="text-bambu-gray mb-4">
                      {$t('kProfiles.noKProfilesDesc', { diameter: nozzleDiameter })}
                    </p>
                    <Button onclick={() => (showAddModal = true)}>
                      <Plus class="w-4 h-4" />
                      {$t('kProfiles.createFirstProfile')}
                    </Button>
                  </CardContent>
                </Card>
              {/if}
            {/if}
          {/if}
        {/if}
        {#if editingProfile && selectedPrinter}{@const { note, key } = getNoteWithKey(editingProfile)}
          <KProfileModal
            profile={editingProfile}
            printerId={selectedPrinter}
            {nozzleDiameter}
            existingProfiles={allProfiles?.profiles || kprofiles?.profiles}
            builtinFilaments={enrichedBuiltinFilaments}
            {isDualNozzle}
            initialNote={note}
            initialNoteKey={key}
            onSaveNote={handleSaveNote}
            {hasPermission}
            onClose={() => {
              editingProfile = null;
              refetchProfiles(); // Refetch after close (handles delete case)
            }}
            onSave={() => {
              editingProfile = null;
              refetchProfiles();
            }}
          />
        {/if}
        {#if showAddModal && selectedPrinter}
          <KProfileModal
            printerId={selectedPrinter}
            {nozzleDiameter}
            existingProfiles={allProfiles?.profiles || kprofiles?.profiles}
            builtinFilaments={enrichedBuiltinFilaments}
            {isDualNozzle}
            onSaveNote={handleSaveNote}
            {hasPermission}
            onClose={() => {
              showAddModal = false;
              refetchProfiles(); // Refetch after close
            }}
            onSave={() => {
              showAddModal = false;
              refetchProfiles();
            }}
          />
        {/if}
        {#if copyingProfile && selectedPrinter}
          <KProfileModal
            printerId={selectedPrinter}
            {nozzleDiameter}
            existingProfiles={allProfiles?.profiles || kprofiles?.profiles}
            builtinFilaments={enrichedBuiltinFilaments}
            {isDualNozzle}
            onSaveNote={handleSaveNote}
            {hasPermission}
            copyFrom={copyingProfile}
            onClose={() => {
              copyingProfile = null;
              refetchProfiles();
            }}
            onSave={() => {
              copyingProfile = null;
              refetchProfiles();
            }}
          />
        {/if}
        {#if deletion}
          <div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4">
            <Card className="w-full max-w-sm">
              <CardContent className="p-6">
                <div class="flex items-center gap-3 mb-4">
                  <div class="w-10 h-10 rounded-full bg-red-500/20 flex items-center justify-center">
                    <Trash2 class="w-5 h-5 text-red-500" />
                  </div>
                  <div>
                    <h3 class="text-lg font-semibold text-white">{$t('kProfiles.bulkDelete.title')}</h3>
                    <p class="text-sm text-bambu-gray">{$t('kProfiles.bulkDelete.cannotUndo')}</p>
                  </div>
                </div>
                <p class="text-bambu-gray mb-6">
                  {$t('kProfiles.bulkDelete.message', { count: deletion.profiles.length })}
                </p>
                <div class="flex gap-3">
                  <Button
                    variant="secondary"
                    onclick={() => (deletion = null)}
                    disabled={bulkDeleteInProgress}
                    class="flex-1"
                  >
                    {$t('common.cancel')}
                  </Button>
                  <Button
                    onclick={executeBulkDelete}
                    disabled={bulkDeleteInProgress}
                    class="flex-1 bg-red-500 hover:bg-red-600 text-white"
                  >
                    {#if bulkDeleteInProgress}
                      <Loader2 class="w-4 h-4 animate-spin" />
                    {:else}
                      <Trash2 class="w-4 h-4" />
                    {/if}
                    {$t('common.delete')}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>
        {/if}
      {/if}
    {/if}
  {/if}
{/if}
