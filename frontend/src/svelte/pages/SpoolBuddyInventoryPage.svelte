<script lang="ts">
  import { Search, X, Package } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { filterSpoolsByQuery } from '../../utils/inventorySearch';
  import AssignToAmsModal from './inventory/AssignToAmsModal.svelte';
  import FilterPill from './inventory/FilterPill.svelte';
  import CatalogCard from './inventory/CatalogCard.svelte';
  import SpoolDetailModal from './inventory/SpoolDetailModal.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import { showToast } from '../toast.svelte';
  import { kiosk, observeKioskState } from './inventory/kiosk.svelte';
  import { t as translations } from '../i18n';
  import { type SlotInfo, type FilterMode } from './inventory/SpoolBuddyInventoryPageTypes';

  const deviceState = observeKioskState();
  const sbState = $derived(deviceState.current);
  const selectedPrinterId = $derived(kiosk.selectedPrinterId);
  const t = $derived($translations);
  let searchQuery = $state.raw('');
  let filterMode = $state.raw<FilterMode>('all');
  let selectedSpoolId = $state.raw<number | null>(null);
  let showAssignAmsModal = $state.raw(false);
  $effect.pre(() => {
    void selectedPrinterId;
    showAssignAmsModal = false;
  });
  const spoolmanSettingsQuery = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: spoolmanSettings } = $derived(spoolmanSettingsQuery.current);
  const spoolmanMode = $derived(
    spoolmanSettings?.spoolman_enabled === 'true' && !!spoolmanSettings?.spoolman_url,
  );
  const spoolsQuery = createQuery(() => ({
    queryKey: [spoolmanMode ? 'spoolman-inventory-spools' : 'inventory-spools', 'active'],
    queryFn: () => (spoolmanMode ? api.getSpoolmanInventorySpools(false) : api.getSpools(false)),
    enabled: spoolmanSettings !== undefined,
    refetchInterval: 30000,
  }));
  const { data: spools = [], isLoading, refetch: refetchSpools } = $derived(spoolsQuery.current);
  const assignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments'],
    queryFn: () => api.getAssignments(),
    refetchInterval: 30000,
    enabled: !spoolmanMode,
  }));
  const { data: assignments = [] } = $derived(assignmentsQuery.current);
  const spoolmanAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    refetchInterval: 30000,
    enabled: spoolmanMode,
  }));
  const { data: spoolmanAssignments = [] } = $derived(spoolmanAssignmentsQuery.current);
  const unassignSpoolMutation = createMutation({
    mutationFn: (spoolId: number) => api.unassignSpoolmanSlot(spoolId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      void queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      void queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
    },
    onError: () => showToast(t('inventory.unassignFailed', 'Failed to unassign spool'), 'error'),
  });
  // Build assignment lookup: spool_id → SlotInfo
  const assignmentMap = $derived.by((): Record<number, SlotInfo> => {
    if (spoolmanMode) {
      const map: Record<number, SlotInfo> = {};
      spoolmanAssignments.forEach((a) => {
        map[a.spoolman_spool_id] = { ams_id: a.ams_id, tray_id: a.tray_id };
      });
      return map;
    }
    const map: Record<number, SlotInfo> = {};
    assignments.forEach((a) => {
      map[a.spool_id] = { ams_id: a.ams_id, tray_id: a.tray_id, printer_name: a.printer_name };
    });
    return map;
  });
  const activeSpools = $derived.by(() => spools.filter((s) => !s.archived_at));
  // Spools that have an AMS assignment
  const assignedSpoolIds = $derived.by(() => new Set(Object.keys(assignmentMap).map(Number)));
  const inAmsCount = $derived.by(() => activeSpools.filter((s) => assignedSpoolIds.has(s.id)).length);
  // Unique materials for filter pills
  const materials = $derived.by(() => {
    const set = new Set<string>();
    activeSpools.forEach((s) => set.add(s.material));
    return Array.from(set).sort();
  });
  // Filter and sort
  const filteredSpools = $derived.by(() => {
    let list = activeSpools;

    if (filterMode === 'in_ams') {
      list = list.filter((s) => assignedSpoolIds.has(s.id));
    } else if (filterMode !== 'all') {
      list = list.filter((s) => s.material === filterMode);
    }

    list = filterSpoolsByQuery(list, searchQuery.trim());

    // Sort: assigned spools first (by slot label), then by most recently updated
    return [...list].sort((a, b) => {
      const aAssigned = assignedSpoolIds.has(a.id) ? 0 : 1;
      const bAssigned = assignedSpoolIds.has(b.id) ? 0 : 1;
      if (aAssigned !== bAssigned) return aAssigned - bAssigned;
      return new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime();
    });
  });
</script>

<div class="h-full flex flex-col">
  <div class="px-3 pt-3 pb-2 space-y-2.5">
    <div class="relative">
      <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-white/40" />
      <input
        type="text"
        value={searchQuery}
        oninput={(e) => (searchQuery = e.currentTarget.value)}
        placeholder={t('spoolbuddy.inventory.searchPlaceholder', 'Search spools...')}
        class="w-full pl-9 pr-8 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-sm text-white placeholder-white/30 focus:outline-none focus:border-bambu-green"
      />
      {#if searchQuery}<button
          onclick={() => (searchQuery = '')}
          class="absolute right-2 top-1/2 -translate-y-1/2 text-white/40 hover:text-white/60"
        >
          <X class="w-4 h-4" />
        </button>{/if}
    </div>

    <div class="flex gap-1.5 overflow-x-auto no-scrollbar">
      <FilterPill
        active={filterMode === 'all'}
        onClick={() => (filterMode = 'all')}
        label={`${t('spoolbuddy.inventory.all', 'All')} (${activeSpools.length})`}
        green
      />
      {#if inAmsCount > 0}<FilterPill
          active={filterMode === 'in_ams'}
          onClick={() => (filterMode = 'in_ams')}
          label={`${t('spoolbuddy.inventory.inAms', 'In AMS')} (${inAmsCount})`}
        />{/if}
      {#each materials as mat (mat)}
        <FilterPill
          active={filterMode === mat}
          onClick={() => (filterMode = filterMode === mat ? 'all' : mat)}
          label={mat}
        />
      {/each}
    </div>
  </div>

  <div class="flex-1 overflow-y-auto px-3 pb-3">
    {#if isLoading}<div class="flex items-center justify-center py-16">
        <div class="w-8 h-8 border-2 border-bambu-green border-t-transparent rounded-full animate-spin"></div>
      </div>{:else if filteredSpools.length === 0}<div
        class="flex flex-col items-center justify-center py-16 text-white/30"
      >
        <Package class="w-12 h-12 mb-3" />
        <p class="text-sm">
          {searchQuery || filterMode !== 'all'
            ? t('spoolbuddy.inventory.noResults', 'No spools match your filters')
            : t('spoolbuddy.inventory.empty', 'No spools in inventory')}
        </p>
      </div>{:else}<div class="grid grid-cols-[repeat(auto-fill,minmax(130px,1fr))] gap-2">
        {#each filteredSpools as spool (spool.id)}
          <CatalogCard
            {spool}
            assignment={assignmentMap[spool.id]}
            onClick={() => (selectedSpoolId = spool.id)}
          />
        {/each}
      </div>{/if}
  </div>

  {#if selectedSpoolId != null}{@const liveSpool = spools.find((s) => s.id === selectedSpoolId)}
    {#if liveSpool}{@const handleCloseDetail = () => {
        selectedSpoolId = null;
        showAssignAmsModal = false;
      }}

      {#if !showAssignAmsModal}
        <SpoolDetailModal
          spool={liveSpool}
          assignment={assignmentMap[liveSpool.id]}
          {sbState}
          onSyncWeight={() => {
            void refetchSpools();
          }}
          onAssignToAms={() => (showAssignAmsModal = true)}
          onUnassignFromAms={spoolmanMode && assignmentMap[liveSpool.id]
            ? () => unassignSpoolMutation.mutate(liveSpool.id)
            : undefined}
          onClose={handleCloseDetail}
        />
      {:else}
        <AssignToAmsModal
          isOpen={showAssignAmsModal}
          onClose={() => (showAssignAmsModal = false)}
          spool={liveSpool}
          printerId={selectedPrinterId}
          {spoolmanMode}
        />
      {/if}
    {/if}{/if}
</div>
