<script lang="ts">
  import {
    Upload,
    Loader2,
    Search,
    Trash2,
    HardDrive,
    Droplet,
    Settings2,
    Layers,
    AlertCircle,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type LocalPreset, type LocalPresetsResponse } from '../../../api/client';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { createQuery, createMutation, queryClient } from '../inventory/query.svelte';
  import Button from '../../Button.svelte';
  import LocalPresetCard from './LocalPresetCard.svelte';
  let searchQuery = $state('');
  let expandedId = $state<number | null>(null);
  let isDragging = $state(false);
  let deleteConfirm = $state<number | null>(null);
  const presetsQuery = createQuery(() => ({
    queryKey: ['localPresets'],
    queryFn: () => api.getLocalPresets(),
  }));
  const { data: presets, isLoading } = $derived(presetsQuery.current);
  const importMutation = createMutation({
    mutationFn: async (files: FileList) => {
      const results = [];
      for (const file of Array.from(files)) {
        const formData = new FormData();
        formData.append('file', file);
        results.push(await api.importLocalPresets(formData));
      }
      return results;
    },
    onSuccess: (results) => {
      queryClient.invalidateQueries({ queryKey: ['localPresets'] });
      // The SliceModal reads from a separate `slicerPresets` query that lists
      // cloud + local + standard in one shot. Without this second invalidation
      // freshly-imported profiles wouldn't appear in the SliceModal dropdown
      // until that query's staleTime elapsed plus a refocus / remount (#1581).
      queryClient.invalidateQueries({ queryKey: ['slicerPresets'] });
      let totalImported = 0;
      let totalSkipped = 0;
      let totalErrors = 0;
      for (const r of results) {
        totalImported += r.imported;
        totalSkipped += r.skipped;
        totalErrors += r.errors.length;
      }

      if (totalImported > 0) {
        showToast($t('profiles.localProfiles.toast.importSuccess', { count: totalImported }));
      }
      if (totalSkipped > 0) {
        showToast($t('profiles.localProfiles.toast.importSkipped', { count: totalSkipped }), 'warning');
      }
      if (totalErrors > 0) {
        showToast($t('profiles.localProfiles.toast.importError', { count: totalErrors }), 'error');
      }
    },
    onError: (err: Error) => {
      showToast(err.message, 'error');
    },
  });
  const deleteMutation = createMutation({
    mutationFn: (id: number) => api.deleteLocalPreset(id),
    onSuccess: (_, id) => {
      // Optimistically drop the row from the cached list so the rendered table
      // updates the instant the DELETE returns. Without this the row stays
      // visible until invalidateQueries' background refetch completes, and a
      // quick re-click on the same row opens a second delete-confirm modal
      // that resolves to a 404 (server already deleted it). The cache holds a
      // grouped response (filament / printer / process), not a flat list.
      queryClient.setQueryData<LocalPresetsResponse>(['localPresets'], (old) => {
        if (!old) return old;
        return {
          filament: old.filament.filter((p) => p.id !== id),
          printer: old.printer.filter((p) => p.id !== id),
          process: old.process.filter((p) => p.id !== id),
        };
      });
      queryClient.invalidateQueries({ queryKey: ['localPresets'] });
      // Match the import path: the SliceModal's `slicerPresets` query needs
      // to be invalidated too, otherwise the deleted preset keeps appearing
      // in the slice dropdown until its 60s staleTime expires plus a
      // refocus / remount (#1581).
      queryClient.invalidateQueries({ queryKey: ['slicerPresets'] });
      deleteConfirm = null;
      showToast($t('profiles.localProfiles.toast.deleted'));
    },
  });
  const handleFiles = (files: FileList | null) => {
    if (!files || files.length === 0) return;
    importMutation.mutate(files);
  };
  const handleDrop = (e: DragEvent) => {
    e.preventDefault();
    isDragging = false;
    handleFiles(e.dataTransfer?.files ?? null);
  };
  const filterPresets = (list: LocalPreset[]) => {
    if (!searchQuery) return list;
    const q = searchQuery.toLowerCase();
    return list.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.filament_type?.toLowerCase().includes(q) ||
        p.filament_vendor?.toLowerCase().includes(q),
    );
  };
  const filaments = $derived.by(() => filterPresets(presets?.filament || []));
  const printers = $derived.by(() => filterPresets(presets?.printer || []));
  const processes = $derived.by(() => filterPresets(presets?.process || []));
  const totalCount = $derived(filaments.length + printers.length + processes.length);
  // Count of imported presets BEFORE the search filter — drives whether the
  // search bar shows at all. Gating the search bar on totalCount (post-filter)
  // made it vanish the moment a query matched nothing, leaving the user unable
  // to clear or edit their search without a page refresh (#1470).
  const hasAnyPresets = $derived(
    (presets?.filament?.length ?? 0) + (presets?.printer?.length ?? 0) + (presets?.process?.length ?? 0) > 0,
  );
</script>

{#if isLoading}
  <div class="flex items-center justify-center py-16">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  <div class="space-y-6">
    {#if hasPermission('settings:update')}
      <div
        role="group"
        ondragover={(e) => {
          e.preventDefault();
          isDragging = true;
        }}
        ondragleave={() => (isDragging = false)}
        ondrop={handleDrop}
        class={`relative border-2 border-dashed rounded-lg p-6 text-center transition-colors ${
          isDragging
            ? 'border-bambu-green bg-bambu-green/10'
            : 'border-bambu-dark-tertiary hover:border-bambu-gray'
        }`}
      >
        <input
          type="file"
          accept=".json,.zip,.orca_filament,.bbscfg,.bbsflmt"
          multiple
          class="absolute inset-0 w-full h-full opacity-0 cursor-pointer"
          onchange={(e) => handleFiles(e.currentTarget.files)}
        />
        {#if importMutation.isPending}
          <div class="flex items-center justify-center gap-2">
            <Loader2 class="w-5 h-5 text-bambu-green animate-spin" />
            <span class="text-bambu-gray">{$t('profiles.localProfiles.importing')}</span>
          </div>
        {:else}
          <Upload class="w-8 h-8 text-bambu-gray mx-auto mb-2" />
          <p class="text-sm text-white font-medium">{$t('profiles.localProfiles.import')}</p>
          <p class="text-xs text-bambu-gray mt-1">{$t('profiles.localProfiles.importDesc')}</p>
        {/if}
      </div>
    {/if}
    {#if hasAnyPresets}
      <div class="relative">
        <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
        <input
          type="text"
          value={searchQuery}
          oninput={(e) => (searchQuery = e.currentTarget.value)}
          placeholder={$t('profiles.localProfiles.search')}
          class="w-full pl-9 pr-4 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
        />
      </div>
    {/if}
    {#if !hasAnyPresets && !isLoading}
      <div class="text-center py-12">
        <HardDrive class="w-12 h-12 text-bambu-gray mx-auto mb-3 opacity-50" />
        <p class="text-bambu-gray">{$t('profiles.localProfiles.noPresets')}</p>
        <p class="text-xs text-bambu-gray/60 mt-1">{$t('profiles.localProfiles.importDesc')}</p>
      </div>
    {/if}
    {#if hasAnyPresets && totalCount === 0 && !isLoading}
      <div class="text-center py-12">
        <Search class="w-12 h-12 text-bambu-gray mx-auto mb-3 opacity-50" />
        <p class="text-bambu-gray">{$t('profiles.localProfiles.noSearchResults')}</p>
      </div>
    {/if}
    {#if totalCount > 0}
      <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
        {#if filaments.length > 0}
          <div>
            <div class="flex items-center gap-2 mb-3">
              <Droplet class="w-4 h-4 text-bambu-green" />
              <h3 class="text-sm font-medium text-white">{$t('profiles.localProfiles.filament')}</h3>
              <span class="text-xs text-bambu-gray">({filaments.length})</span>
            </div>
            <div class="space-y-2">
              {#each filaments as p (p.id)}
                <LocalPresetCard
                  preset={p}
                  onDelete={(id) => (deleteConfirm = id)}
                  onExpand={(next) => {
                    expandedId = next;
                  }}
                  isExpanded={expandedId === p.id}
                />
              {/each}
            </div>
          </div>
        {/if}
        {#if processes.length > 0}
          <div>
            <div class="flex items-center gap-2 mb-3">
              <Layers class="w-4 h-4 text-blue-600 dark:text-blue-400" />
              <h3 class="text-sm font-medium text-white">{$t('profiles.localProfiles.process')}</h3>
              <span class="text-xs text-bambu-gray">({processes.length})</span>
            </div>
            <div class="space-y-2">
              {#each processes as p (p.id)}
                <LocalPresetCard
                  preset={p}
                  onDelete={(id) => (deleteConfirm = id)}
                  onExpand={(next) => {
                    expandedId = next;
                  }}
                  isExpanded={expandedId === p.id}
                />
              {/each}
            </div>
          </div>
        {/if}
        {#if printers.length > 0}
          <div>
            <div class="flex items-center gap-2 mb-3">
              <Settings2 class="w-4 h-4 text-orange-600 dark:text-orange-400" />
              <h3 class="text-sm font-medium text-white">{$t('profiles.localProfiles.printer')}</h3>
              <span class="text-xs text-bambu-gray">({printers.length})</span>
            </div>
            <div class="space-y-2">
              {#each printers as p (p.id)}
                <LocalPresetCard
                  preset={p}
                  onDelete={(id) => (deleteConfirm = id)}
                  onExpand={(next) => {
                    expandedId = next;
                  }}
                  isExpanded={expandedId === p.id}
                />
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}
    {#if deleteConfirm !== null}
      <div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50">
        <div class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg p-6 max-w-sm mx-4">
          <div class="flex items-center gap-2 mb-3">
            <AlertCircle class="w-5 h-5 text-red-600 dark:text-red-400" />
            <h3 class="text-white font-medium">{$t('profiles.localProfiles.deleteConfirmTitle')}</h3>
          </div>
          <p class="text-sm text-bambu-gray mb-4">{$t('profiles.localProfiles.deleteConfirm')}</p>
          <div class="flex justify-end gap-2">
            <Button variant="secondary" size="sm" onclick={() => (deleteConfirm = null)}>
              {$t('profiles.localProfiles.cancel')}
            </Button>
            <Button
              variant="danger"
              size="sm"
              onclick={() => deleteConfirm !== null && deleteMutation.mutate(deleteConfirm)}
              disabled={deleteMutation.isPending}
            >
              {#if deleteMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Trash2 class="w-4 h-4" />
              {/if}
              {$t('profiles.localProfiles.delete')}
            </Button>
          </div>
        </div>
      </div>
    {/if}
  </div>
{/if}
