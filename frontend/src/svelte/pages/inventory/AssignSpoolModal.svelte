<script lang="ts">
  import { dismissOutside } from './dialog';
  import { queryKeys } from '../../../api/queryKeys';
  import { X, Loader2, Package, Search } from '@lucide/svelte';
  import { api, type InventorySpool, type SpoolAssignment } from '../../../api/client';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { filterSpoolsByQuery } from '../../../utils/inventorySearch';
  import { getSwatchStyle } from '../../../utils/colors';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { showToast } from '../../toast.svelte';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  interface AssignSpoolModalProps {
    isOpen: boolean;
    onClose: () => void;
    printerId: number;
    amsId: number;
    trayId: number;
    trayInfo?: {
      type: string;
      material?: string;
      profile?: string;
      color: string;
      location: string;
    };
    spoolmanEnabled?: boolean;
  }
  let { isOpen, onClose, printerId, amsId, trayId, trayInfo, spoolmanEnabled }: AssignSpoolModalProps =
    $props();
  const t = $derived($translations);
  let disableFiltering = $state.raw(false);
  let selectedSpoolId = $state.raw<number | null>(null);
  let selectedSpoolmanSpoolId = $state.raw<number | null>(null);
  $effect(() => {
    selectedSpoolId = null;
    selectedSpoolmanSpoolId = null;
  });
  let searchFilter = $state.raw('');
  let pendingAssignId = $state.raw<number | null>(null);
  let showMismatchConfirm = $state.raw(false);
  // Profile-only mismatch no longer triggers the popup — the backend's
  // `apply_spool_to_slot_via_mqtt` pushes the spool's slicer profile to the
  // AMS slot on every assign anyway, so warning the user about a profile
  // delta then "fixing" it during the same action was friction without
  // benefit (#1552). Material mismatch still warns because the firmware can
  // refuse a print when type doesn't match; combined material+profile
  // mismatches keep the profile detail in the same popup as the material
  // warning.
  let mismatchDetails = $state.raw<{
    type: 'material' | 'partial' | 'material_profile' | 'partial_profile';
    spoolMaterial: string;
    trayMaterial: string;
    spoolProfile?: string;
    trayProfile?: string;
  } | null>(null);
  $effect(() => {
    if (isOpen) {
      disableFiltering = false;
    }
  });
  // Unique cache key — different consumers of `['inventory-spools']` call
  // `getSpools()` with different `includeArchived` arguments (InventoryPage:
  // true, SpoolBuddyDashboard / SpoolBuddyInventoryPage: false), but they
  // all share the same key. Query Core treats them as one query and
  // serves whichever response landed first, so a SpoolBuddy component
  // priming the cache with the archived-excluded payload makes the picker
  // miss spools that *are* archived OR (more subtly) miss any spool that
  // wasn't yet present when SpoolBuddy ran its initial fetch. The picker
  // gets its own key + a fetch-everything call so this consumer is never
  // at the mercy of someone else's cache state. Archived spools are then
  // explicitly excluded client-side because the backend rejects archived
  // assignments with HTTP 400 anyway, so listing them would only let the
  // user click a button that fails.
  const spoolsQuery = createQuery(() => ({
    queryKey: ['inventory-spools', 'assign-modal'],
    queryFn: () => api.getSpools(true),
    enabled: isOpen && !spoolmanEnabled,
  }));
  const { data: spools, isLoading } = $derived(spoolsQuery.current);
  const assignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments'],
    queryFn: () => api.getAssignments(),
    enabled: isOpen,
  }));
  const { data: assignments } = $derived(assignmentsQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: () => api.getSettings(),
    enabled: isOpen,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const spoolmanSpoolsQuery = createQuery(() => ({
    queryKey: ['spoolman-inventory-spools', 'assign-modal'],
    queryFn: () => api.getSpoolmanInventorySpools(false),
    enabled: isOpen && !!spoolmanEnabled,
  }));
  const { data: spoolmanSpools, isLoading: spoolmanLoading } = $derived(spoolmanSpoolsQuery.current);
  // Spoolman SlotAssignments across all printers — used to filter out spools
  // already bound to another slot. Without this filter the modal offers spools
  // that are already in use elsewhere (e.g. an h2d-1 slot's spool appearing
  // in the x1c-2 assign list), and assigning would silently steal it from
  // the other printer's slot.
  const allSpoolmanAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments-all'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: isOpen && !!spoolmanEnabled,
  }));
  const { data: allSpoolmanAssignments } = $derived(allSpoolmanAssignmentsQuery.current);
  const slotsReady = $derived(allSpoolmanAssignmentsQuery.current.isSuccess &&
    !allSpoolmanAssignmentsQuery.current.isFetching);
  // ids of spools already in some Spoolman slot — excluding the current slot
  // (so a user could in theory re-pick the same spool, though the modal is
  // typically only opened from empty slots).
  const assignedSpoolmanSpoolIds = $derived.by(() => {
    if (!allSpoolmanAssignments) return new Set<number>();
    return new Set(
      allSpoolmanAssignments
        .filter((a) => !(a.printer_id === printerId && a.ams_id === amsId && a.tray_id === trayId))
        .map((a) => a.spoolman_spool_id),
    );
  });
  // #1414: nudge the printer to republish its state after we assign a
  // spool. The backend assign-spool path already issues an MQTT command,
  // but firmware (especially A1 mini external slots and any non-RFID
  // assignment) doesn't always echo the new tray state back on its own,
  // so the printer card sits on stale data and the user has to press
  // Force-refresh to see the assignment. Calling /refresh-status forces
  // a pushall the way the Force-refresh button does. Failures are
  // intentionally swallowed — the assignment itself succeeded; if the
  // refresh is offline the next poll / websocket update will catch up.
  const nudgePrinterRepublish = () => {
    api.refreshPrinterStatus(printerId).catch(() => {});
    queryClient.invalidateQueries({ queryKey: queryKeys.printerStatus(printerId) });
  };
  const assignMutation = createMutation({
    mutationFn: (spoolId: number) =>
      api.assignSpool({ spool_id: spoolId, printer_id: printerId, ams_id: amsId, tray_id: trayId }),
    onSuccess: (newAssignment) => {
      // Immediately update cache so UI reflects the new assignment without waiting for refetch
      queryClient.setQueryData<SpoolAssignment[]>(['spool-assignments'], (old) => {
        const filtered = (old || []).filter(
          (a) => !(a.printer_id === printerId && a.ams_id === amsId && a.tray_id === trayId),
        );
        filtered.push(newAssignment);
        return filtered;
      });
      queryClient.invalidateQueries({ queryKey: ['spool-assignments'] });
      nudgePrinterRepublish();
      // When the AMS slot was empty at assign time (tray_state ∈ {9, 10}), the
      // backend persists the assignment but deliberately skips the MQTT
      // `ams_filament_setting` push because Bambu firmware drops it silently
      // for empty slots. `on_ams_change` re-fires the configuration once a
      // spool is detected in the slot (#1680). The success-but-pending case
      // gets a distinct toast so the user understands the slot hasn't been
      // configured on the printer yet — saying "AMS slot configured" reads
      // as a lie in that state. Mirror of `AssignToAmsModal.svelte`,
      // which has handled this since the SpoolBuddy assign flow shipped.
      const toastKey = newAssignment.pending_config
        ? 'inventory.assignPendingInsert'
        : 'inventory.assignSuccess';
      showToast(t(toastKey), 'success');
      showMismatchConfirm = false;
      pendingAssignId = null;
      mismatchDetails = null;
      onClose();
    },
    onError: (error: Error) => {
      showToast(`${t('inventory.assignFailed')}: ${error.message}`, 'error');
    },
  });
  const assignSpoolmanMutation = createMutation({
    mutationFn: (spoolmanSpoolId: number) =>
      api.assignSpoolmanSlot({
        spoolman_spool_id: spoolmanSpoolId,
        printer_id: printerId,
        ams_id: amsId,
        tray_id: trayId,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      nudgePrinterRepublish();
      showToast(t('inventory.assignSuccess'), 'success');
      onClose();
    },
    onError: (error: Error) => {
      showToast(`${t('inventory.assignFailed')}: ${error.message}`, 'error');
    },
  });
  // --- Material/profile mismatch logic ---
  const normalizeValue = (value: string | undefined | null) => (value ?? '').trim().toUpperCase();
  const checkMaterialMatch = (
    spoolMaterial: string | undefined | null,
    trayMaterial: string | undefined | null,
  ): 'exact' | 'partial' | 'none' => {
    const normalizedSpool = normalizeValue(spoolMaterial);
    const normalizedTray = normalizeValue(trayMaterial);

    if (!normalizedSpool || !normalizedTray) return 'none';
    if (normalizedSpool === normalizedTray) return 'exact';
    if (normalizedTray.includes(normalizedSpool) || normalizedSpool.includes(normalizedTray)) {
      return 'partial';
    }

    return 'none';
  };
  // Bambu Studio / OrcaSlicer profile names carry a printer/nozzle/variant qualifier after
  // `@` (e.g. "Devil Design PLA Basic @Bambu Lab H2D 0.4 nozzle (Custom)"), while the tray's
  // profile is typically the bare base name. Strip the qualifier before comparing so identical
  // base profiles don't trigger a mismatch warning (#1047).
  const stripProfileQualifier = (value: string) => value.split('@')[0].trim();
  const checkProfileMatch = (
    spoolProfile: string | undefined | null,
    trayProfile: string | undefined | null,
  ): boolean => {
    const normalizedSpoolProfile = stripProfileQualifier(normalizeValue(spoolProfile));
    const normalizedTrayProfile = stripProfileQualifier(normalizeValue(trayProfile));

    if (!normalizedSpoolProfile || !normalizedTrayProfile) return false;

    return normalizedSpoolProfile === normalizedTrayProfile;
  };
  // Filter out spools already assigned to other slots
  const assignedSpoolIds = $derived(
    new Set(
      (assignments || [])
        .filter((a) => !(a.printer_id === printerId && a.ams_id === amsId && a.tray_id === trayId))
        .map((a) => a.spool_id),
    ),
  );
  // Show every spool that isn't already taken by another slot — including
  // RFID-tagged Bambu Lab spools (#1133). The earlier "manual spools only"
  // gate (tag_uid && tray_uuid both null) blocked the workflow where a
  // user has a Bambu Lab spool in inventory but doesn't want to scan it
  // via SpoolBuddy NFC every time and just wants to pick it from the list.
  // External slots (amsId 254/255) have always been allowed to pick from
  // any spool because the slot itself has no RFID reader; that
  // distinction collapses now that AMS slots also accept any spool.
  //
  // The "Show all spools" toggle (disableFiltering) bypasses BOTH this
  // gate and the material/profile filter below, making it a real escape
  // hatch for cases where MQTT has auto-reassigned a spool to another
  // slot a fraction of a second after a manual unassign — without this,
  // the toggle's label is a lie ("Show all" but actually filters by
  // assignment). The backend's assign_spool route is upsert-per-
  // (printer, ams, tray), so picking a spool that's currently taken by
  // a different slot creates a second assignment row; that's a foot-gun
  // for normal flows but exactly the recovery path the toggle is for.
  const availableSpools = $derived(
    spools?.filter(
      (spool: InventorySpool) => !spool.archived_at && (disableFiltering || !assignedSpoolIds.has(spool.id)),
    ),
  );
  // Filtering logic with toggle: search filter always applies, AMS tray profile filter is optional.
  // Show a spool if EITHER the slicer profile matches exactly OR the material overlaps with the
  // tray's material (partial-match both directions — "PLA" spool accepts a "PLA Basic" slot and
  // vice versa). Manually-added inventory spools typically have no slicer_filament_name; gating
  // on strict profile equality alone hid them even when the material matched (#1047).
  const filteredSpools = $derived.by(() => {
    let filteredSpools = availableSpools;
    if (!disableFiltering) {
      const trayProfile = stripProfileQualifier(normalizeValue(trayInfo?.profile));
      const trayMaterial = normalizeValue(trayInfo?.material || trayInfo?.type);
      if (trayProfile || trayMaterial) {
        filteredSpools = filteredSpools?.filter((spool: InventorySpool) => {
          const spoolProfile = stripProfileQualifier(
            normalizeValue(spool.slicer_filament_name || spool.slicer_filament),
          );
          const spoolMaterial = normalizeValue(spool.material);
          if (trayProfile && spoolProfile && spoolProfile === trayProfile) return true;
          if (trayMaterial && spoolMaterial) {
            return (
              spoolMaterial === trayMaterial ||
              trayMaterial.includes(spoolMaterial) ||
              spoolMaterial.includes(trayMaterial)
            );
          }
          // Neither side has filterable info on whatever dimension remains — show it.
          return !spoolProfile && !spoolMaterial;
        });
      }
    }
    if (searchFilter && filteredSpools) {
      filteredSpools = filterSpoolsByQuery(filteredSpools, searchFilter);
    }

    return filteredSpools;
  });
  const handleAssign = () => {
    if (selectedSpoolmanSpoolId !== null) {
      if (!slotsReady || assignedSpoolmanSpoolIds.has(selectedSpoolmanSpoolId)) return;
      assignSpoolmanMutation.mutate(selectedSpoolmanSpoolId);
      return;
    }
    if (!selectedSpoolId) return;
    const selectedSpool = spools?.find((spool: InventorySpool) => spool.id === selectedSpoolId);
    if (!selectedSpool) {
      showToast(t('inventory.assignFailed'), 'error');
      return;
    }

    if (!settings?.disable_filament_warnings && trayInfo) {
      const trayMaterial = trayInfo.material || trayInfo.type;
      const materialMatchResult = checkMaterialMatch(selectedSpool.material, trayMaterial);
      const spoolProfile = selectedSpool.slicer_filament_name || selectedSpool.slicer_filament;
      const trayProfile = trayInfo.profile || trayInfo.type;
      const profileMatches = checkProfileMatch(spoolProfile, trayProfile);

      // Only material-bearing mismatches warn — profile-only deltas are
      // silently resolved by the backend's AMS reconfigure on every assign
      // (#1552).
      if (materialMatchResult !== 'exact') {
        let mismatchType: 'material' | 'partial' | 'material_profile' | 'partial_profile';
        if (materialMatchResult === 'none' && !profileMatches) {
          mismatchType = 'material_profile';
        } else if (materialMatchResult === 'partial' && !profileMatches) {
          mismatchType = 'partial_profile';
        } else if (materialMatchResult === 'none') {
          mismatchType = 'material';
        } else {
          mismatchType = 'partial';
        }

        pendingAssignId = selectedSpoolId;
        mismatchDetails = {
          type: mismatchType,
          spoolMaterial: selectedSpool.material || '',
          trayMaterial: trayMaterial || '',
          spoolProfile: spoolProfile || undefined,
          trayProfile: trayProfile || undefined,
        };
        showMismatchConfirm = true;
        return;
      }
    }
    assignMutation.mutate(selectedSpoolId);
  };
  const handleConfirmMismatch = () => {
    if (!pendingAssignId) return;
    assignMutation.mutate(pendingAssignId);
    showMismatchConfirm = false;
    pendingAssignId = null;
  };
</script>

{#if isOpen}
  <div class="fixed inset-0 z-[100] flex items-start sm:items-center justify-center p-4 overflow-y-auto">
    <div class="absolute inset-0 bg-black/60 backdrop-blur-sm" use:dismissOutside={onClose}></div>
    <div
      class="relative w-full max-w-2xl bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] overflow-hidden flex flex-col my-auto"
    >
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center gap-2">
          <Package class="w-5 h-5 text-bambu-green" />
          <h2 class="text-lg font-semibold text-white">{t('inventory.assignSpool')}</h2>
        </div>
        <button
          aria-label={t('common.close')}
          onclick={onClose}
          class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
          ><X class="w-5 h-5" />
        </button>
      </div>

      <div class="p-4 space-y-4 overflow-y-auto">
        {#if trayInfo}<div class="p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
            <p class="text-xs text-bambu-gray mb-1">{t('inventory.selectSpool')}:</p>
            <div class="flex items-center gap-2">
              {#if trayInfo.color}<span
                  class="w-4 h-4 rounded-full border border-black/20"
                  use:styles={{ backgroundColor: `#${trayInfo.color}` }}
                ></span>{/if}
              <span class="text-white font-medium">{trayInfo.type || t('ams.emptySlot')}</span>
              <span class="text-bambu-gray">({trayInfo.location})</span>
            </div>
          </div>{/if}

        <div class="relative">
          <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
          <input
            type="text"
            value={searchFilter}
            oninput={(e) => (searchFilter = e.currentTarget.value)}
            placeholder={t('inventory.searchSpools')}
            class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray focus:outline-none focus:border-bambu-green"
          />
        </div>

        <div class="space-y-3">
          {#if !spoolmanEnabled}{#if isLoading}<div class="flex justify-center py-8">
                <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
              </div>{:else if filteredSpools && filteredSpools.length > 0}<div
                class="max-h-96 overflow-y-auto grid grid-cols-2 sm:grid-cols-3 gap-2"
              >
                {#each filteredSpools as spool (spool.id)}
                  <button
                    onclick={() => {
                      selectedSpoolId = spool.id;
                      selectedSpoolmanSpoolId = null;
                    }}
                    title={spool.note || undefined}
                    class={`p-2.5 rounded-lg border text-left transition-colors ${
                      selectedSpoolId === spool.id
                        ? 'bg-bambu-green/20 border-bambu-green'
                        : 'bg-bambu-dark border-bambu-dark-tertiary hover:border-bambu-gray'
                    }`}
                  >
                    <p class="text-white text-sm font-medium truncate">
                      {spool.brand ? `${spool.brand} ` : ''}{spool.material}{spool.subtype
                        ? ` ${spool.subtype}`
                        : ''}
                    </p>
                    <div class="flex items-center gap-1.5 mt-1">
                      {#if spool.rgba}<span
                          class="w-3 h-3 rounded-full border border-black/20 flex-shrink-0"
                          use:styles={getSwatchStyle(spool.rgba)}
                        ></span>{/if}
                      <span class="text-xs text-bambu-gray truncate">{spool.color_name || ''}</span>
                    </div>
                    {#if spool.label_weight}<p class="text-xs text-bambu-gray mt-1">
                        {Math.max(0, Math.round(spool.label_weight - spool.weight_used))} / {spool.label_weight}g
                      </p>{/if}
                    {#if spool.note}<p
                        class="text-[10px] text-bambu-gray/70 mt-1 truncate"
                        title={spool.note}
                      >
                        {spool.note}
                      </p>{/if}
                  </button>
                {/each}
              </div>{:else if availableSpools && availableSpools.length === 0}<div
                class="text-center py-8 text-bambu-gray"
              >
                <p>{t('inventory.noAvailableSpools')}</p>

                {#if spools}<p class="text-[10px] mt-2 opacity-60">
                    {spools.length} fetched · {spools.filter((s) => s.archived_at).length} archived ·{' '}
                    {spools.filter((s) => assignedSpoolIds.has(s.id)).length} assigned to other slots
                  </p>{/if}
              </div>{:else}<div class="text-center py-8 text-bambu-gray">
                <p>{t('inventory.noSpoolsMatch')}</p>
                {#if availableSpools}<p class="text-[10px] mt-2 opacity-60">
                    {availableSpools.length} unassigned spools — {availableSpools.length -
                      (filteredSpools?.length ?? 0)} filtered by tray match. Try "Show all spools".
                  </p>{/if}
              </div>{/if}{/if}
          {#if spoolmanEnabled}
            {#if allSpoolmanAssignmentsQuery.current.isError}
              <Button onclick={() => void allSpoolmanAssignmentsQuery.current.refetch()}>{t('common.retry')}</Button>
            {:else if spoolmanLoading || !slotsReady}<div class="flex justify-center py-4">
                <Loader2 class="w-5 h-5 text-bambu-green animate-spin" />
              </div>{:else if spoolmanSpools && spoolmanSpools.filter((s) => !s.archived_at && !assignedSpoolmanSpoolIds.has(s.id)).length > 0}
              <p class="text-xs font-medium text-bambu-gray uppercase tracking-wide pt-1">
                {t('inventory.spoolmanSpools')}
              </p>
              <div class="max-h-64 overflow-y-auto grid grid-cols-2 sm:grid-cols-3 gap-2">
                {#each filterSpoolsByQuery( spoolmanSpools.filter((s) => !s.archived_at && !assignedSpoolmanSpoolIds.has(s.id)), searchFilter ) as spool (`spoolman-${spool.id}`)}
                  <button
                    onclick={() => {
                      selectedSpoolmanSpoolId = spool.id;
                      selectedSpoolId = null;
                    }}
                    title={spool.note || undefined}
                    class={`p-2.5 rounded-lg border text-left transition-colors ${
                      selectedSpoolmanSpoolId === spool.id
                        ? 'bg-bambu-green/20 border-bambu-green'
                        : 'bg-bambu-dark border-bambu-dark-tertiary hover:border-bambu-gray'
                    }`}
                  >
                    <p class="text-white text-sm font-medium truncate">
                      {spool.brand ? `${spool.brand} ` : ''}{spool.material}{spool.subtype
                        ? ` ${spool.subtype}`
                        : ''}
                    </p>
                    <div class="flex items-center gap-1.5 mt-1">
                      {#if spool.rgba}<span
                          class="w-3 h-3 rounded-full border border-black/20 flex-shrink-0"
                          use:styles={getSwatchStyle(spool.rgba)}
                        ></span>{/if}
                      <span class="text-xs text-bambu-gray truncate">{spool.color_name || ''}</span>
                    </div>
                    {#if spool.label_weight}<p class="text-xs text-bambu-gray mt-1">
                        {Math.max(0, Math.round(spool.label_weight - spool.weight_used))} / {spool.label_weight}g
                      </p>{/if}
                    {#if spool.note}<p
                        class="text-[10px] text-bambu-gray/70 mt-1 truncate"
                        title={spool.note}
                      >
                        {spool.note}
                      </p>{/if}
                  </button>
                {/each}
              </div>
            {/if}
          {/if}
        </div>
      </div>

      <div class="flex justify-between items-center p-4 border-t border-bambu-dark-tertiary">
        <div class="flex items-center gap-2">
          <input
            id="disable-filtering-toggle"
            type="checkbox"
            checked={disableFiltering}
            onchange={() => (disableFiltering = !disableFiltering)}
            class="accent-bambu-green w-4 h-4 rounded focus:ring-0 border-bambu-dark-tertiary"
          />
          <label for="disable-filtering-toggle" class="text-xs text-bambu-gray select-none cursor-pointer">
            {t('inventory.showAllSpools')}
          </label>
        </div>
        <div class="flex gap-2">
          <Button variant="secondary" onclick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button
            onclick={handleAssign}
            disabled={(spoolmanEnabled && (!slotsReady || selectedSpoolmanSpoolId === null || assignedSpoolmanSpoolIds.has(selectedSpoolmanSpoolId))) ||
              (!selectedSpoolId && selectedSpoolmanSpoolId === null) ||
              assignMutation.isPending ||
              assignSpoolmanMutation.isPending}
          >
            {#if assignMutation.isPending || assignSpoolmanMutation.isPending}
              <Loader2 class="w-4 h-4 animate-spin" />
              {t('inventory.assigning')}
            {:else}
              <Package class="w-4 h-4" />
              {t('inventory.assignSpool')}
            {/if}
          </Button>
        </div>
      </div>
      {#if assignMutation.isError}<div
          class="mx-4 mb-4 p-2 bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 rounded text-sm text-red-700 dark:text-red-400"
        >
          {(assignMutation.error as Error).message}
        </div>{/if}
    </div>
  </div>
  {#if showMismatchConfirm && trayInfo && selectedSpoolId && mismatchDetails}{@const { message } = (() => {
      let message = '';
      if (mismatchDetails.type === 'material') {
        message = t('inventory.assignMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: trayInfo.location,
        });
      } else if (mismatchDetails.type === 'partial') {
        message = t('inventory.assignPartialMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: trayInfo.location,
        });
      } else if (mismatchDetails.type === 'material_profile') {
        message = `${t('inventory.assignMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: trayInfo.location,
        })}\n\n${t('inventory.assignProfileMismatchMessage', {
          spoolProfile: mismatchDetails.spoolProfile || t('common.unknown'),
          trayProfile: mismatchDetails.trayProfile || t('common.unknown'),
          location: trayInfo.location,
        })}`;
      } else if (mismatchDetails.type === 'partial_profile') {
        message = `${t('inventory.assignPartialMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: trayInfo.location,
        })}\n\n${t('inventory.assignProfileMismatchMessage', {
          spoolProfile: mismatchDetails.spoolProfile || t('common.unknown'),
          trayProfile: mismatchDetails.trayProfile || t('common.unknown'),
          location: trayInfo.location,
        })}`;
      }
      message = `${message}\n\n${t('inventory.assignReconfigureNote')}`;
      return { message };
    })()}
    <ConfirmModal
      title={t('inventory.assignMismatchTitle')}
      {message}
      confirmText={t('inventory.assignMismatchConfirm')}
      variant="warning"
      overlayZIndex="z-[110]"
      isLoading={assignMutation.isPending}
      onConfirm={handleConfirmMismatch}
      onCancel={() => {
        if (!assignMutation.isPending) {
          showMismatchConfirm = false;
          pendingAssignId = null;
          mismatchDetails = null;
        }
      }}
    />{/if}
{/if}
