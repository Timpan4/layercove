<script lang="ts">
  import { queryKeys } from '../../api/queryKeys';
  import { api, type InventorySpool, type Printer, type PrinterStatus } from '../../api/client';
  import { kiosk, observeKioskState } from './inventory/kiosk.svelte';
  import SpoolInfoCard from './inventory/SpoolInfoCard.svelte';
  import UnknownTagCard from './inventory/UnknownTagCard.svelte';
  import AssignToAmsModal from './inventory/AssignToAmsModal.svelte';
  import LinkSpoolModal from './inventory/KioskLinkSpoolModal.svelte';
  import IdleSpool from './inventory/IdleSpool.svelte';
  import DeviceOfflineState from './inventory/DeviceOfflineState.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import { showToast } from '../toast.svelte';
  import { t as translations } from '../i18n';
  import { normalizeHexTag, tagsEquivalent } from './inventory/SpoolBuddyDashboardTypes';
  import { createQueries } from './fleet/queries.svelte';

  const deviceState = observeKioskState();
  const sbState = $derived(deviceState.current);
  const selectedPrinterId = $derived(kiosk.selectedPrinterId);
  const t = $derived($translations);
  const spoolmanSettingsQuery = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: spoolmanSettings } = $derived(spoolmanSettingsQuery.current);
  const spoolmanMode = $derived(
    spoolmanSettings?.spoolman_enabled === 'true' && !!spoolmanSettings?.spoolman_url,
  );
  // Fetch spools for stats, tag lookup, and untagged list
  const spoolsQuery = createQuery(() => ({
    queryKey: [spoolmanMode ? 'spoolman-inventory-spools' : 'inventory-spools', 'active'],
    queryFn: () => (spoolmanMode ? api.getSpoolmanInventorySpools(false) : api.getSpools(false)),
    enabled: spoolmanSettings !== undefined,
  }));
  const { data: spools = [], refetch: refetchSpools } = $derived(spoolsQuery.current);
  // Kiosk caveat: the SpoolBuddy display is a long-running browser window with
  // no focus/remount events, so a staleTime alone leaves this cache effectively
  // permanent. When slot assignments change from another client (Bambuddy main
  // UI, direct Spoolman edit, AssignToAmsModal on a separate browser), the
  // kiosk keeps showing the spool as still-assigned forever and isSpoolAssigned
  // reports stale, disabling the Assign button. Polling every 3 s is cheap
  // (slot-assignments/all is a tiny DB query) and bounds staleness to a window
  // operators don't notice.
  const spoolmanSlotAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: spoolmanMode,
    staleTime: 3 * 1000,
    refetchInterval: 3 * 1000,
    refetchIntervalInBackground: false,
  }));
  const { data: spoolmanSlotAssignments = [] } = $derived(spoolmanSlotAssignmentsQuery.current);
  // Fetch printers and their statuses for the status badges
  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: () => api.getPrinters(),
  }));
  const { data: printers = [] } = $derived(printersQuery.current);
  const printerStatuses = createQueries(() =>
    printers.map((printer: Printer) => ({
      queryKey: queryKeys.printerStatus(printer.id),
      queryFn: () => api.getPrinterStatus(printer.id),
      refetchInterval: 10000,
    })),
  );
  const statusQueries = $derived(printerStatuses.current);
  // Plate-clear: collect printers that are waiting for the operator to confirm.
  // The kiosk's API key passes the printers:clear_plate gate (not in the
  // _APIKEY_DENIED_PERMISSIONS set), so no extra perm wiring is needed here.
  const platesPending = $derived(
    printers
      .map((printer: Printer, i: number) => ({
        printer,
        pending: statusQueries[i]?.data?.awaiting_plate_clear === true,
      }))
      .filter((row: { pending: boolean }) => row.pending),
  );
  const clearPlateMutation = createMutation({
    mutationFn: (printerId: number) => api.clearPlate(printerId),
    onSuccess: (_data, printerId) => {
      // Optimistically clear the flag so the row vanishes immediately; the
      // backend already broadcasts a printer_status WS event after clearing,
      // but we don't want the user to see the row linger while that round-trips.
      queryClient.setQueryData(queryKeys.printerStatus(printerId), (old: PrinterStatus | undefined) =>
        old ? { ...old, awaiting_plate_clear: false } : old,
      );
      showToast(t('spoolbuddy.dashboard.plateClearedToast', 'Plate marked as cleared'), 'success');
    },
    onError: () => {
      showToast(t('spoolbuddy.dashboard.plateClearFailed', 'Could not mark plate as cleared'), 'error');
    },
  });
  const unassignSpoolMutation = createMutation({
    mutationFn: (spoolId: number) => api.unassignSpoolmanSlot(spoolId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      void queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      void queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
    },
    onError: () => showToast(t('inventory.unassignFailed', 'Failed to unassign spool'), 'error'),
  });
  // Current Spool card state - persists until user closes or new tag detected
  let displayedTagId = $state.raw<string | null>(null);
  let displayedWeight = $state.raw<number | null>(null);
  let hiddenTagId = $state.raw<string | null>(null);
  let showLinkModal = $state.raw(false);
  let showAssignAmsModal = $state.raw(false);
  let showQuickAddModal = $state.raw(false);
  let quickAddBusy = $state.raw(false);
  let justLinkedSpool = $state.raw<InventorySpool | null>(null);
  // Track current tag from state
  const currentTagId = $derived(sbState.matchedSpool?.tag_uid || sbState.unknownTagUid || sbState.unknownTrayUuid || null);
  const currentWeight = $derived(sbState.weight);
  const weightStable = $derived(sbState.weightStable);
  // Stabilized scale display: only update when change exceeds threshold to prevent bouncing
  let stableDisplayWeight = $state.raw<number | null>(null);
  const WEIGHT_THRESHOLD = 3;
  $effect.pre(() => {
    if (currentWeight === null) {
      stableDisplayWeight = null;
    } else if (
      stableDisplayWeight === null ||
      Math.abs(currentWeight - stableDisplayWeight) >= WEIGHT_THRESHOLD ||
      weightStable
    ) {
      stableDisplayWeight = currentWeight;
    }
  });
  const scaleDisplayValue = $derived(stableDisplayWeight);
  // Find spool by tag_id in the loaded spools list
  const displayedSpool = $derived.by((): InventorySpool | null => {
    if (sbState.matchedSpool?.id) {
      const byId = spools.find((s) => s.id === sbState.matchedSpool?.id);
      if (byId) return byId;
    }
    if (!displayedTagId) return null;
    const uid = normalizeHexTag(displayedTagId);
    if (!uid) return null;
    const exact = spools.filter((s) => normalizeHexTag(s.tag_uid) === uid || normalizeHexTag(s.tray_uuid) === uid);
    if (exact.length) return exact.length === 1 ? exact[0] : null;
    const candidates = spools.filter((s) => tagsEquivalent(s.tag_uid, uid));
    if (candidates.length) return candidates.length === 1 ? candidates[0] : null;
    // A newly linked tray UUID may not match the tag until the next scan.
    return justLinkedSpool;
  });
  // The socket can announce a spool before the inventory refresh completes.
  const effectiveModalSpool = $derived(displayedSpool ?? sbState.matchedSpool);
  const isSpoolAssigned = $derived(
    spoolmanMode && effectiveModalSpool != null
      ? spoolmanSlotAssignments.some((a) => a.spoolman_spool_id === effectiveModalSpool.id)
      : false,
  );
  // A dialog is valid only for the scan and spool it was opened against.
  const scanTarget = $derived(JSON.stringify([currentTagId, sbState.deviceId, sbState.unknownTrayUuid,
    effectiveModalSpool?.id, spoolmanMode]));
  $effect.pre(() => {
    void scanTarget;
    void selectedPrinterId;
    showLinkModal = false;
    showAssignAmsModal = false;
    showQuickAddModal = false;
  });
  // Untagged spools for the Link feature
  const untaggedSpools = $derived.by(() => {
    return spoolmanMode
      ? spools.filter((s) => !s.tag_uid && !s.tray_uuid && !s.archived_at)
      : spools.filter((s) => !s.tag_uid && !s.archived_at);
  });
  // Handle tag detection - show card when tag detected, keep until user closes or new tag
  $effect(() => {
    if (currentTagId) {
      const isHidden = hiddenTagId === currentTagId;
      const isDifferentTag = displayedTagId !== null && displayedTagId !== currentTagId;

      if (isDifferentTag || (!isHidden && displayedTagId !== currentTagId)) {
        displayedTagId = currentTagId;
        displayedWeight = null;
        hiddenTagId = null;
        justLinkedSpool = null;
      }

      // Update weight when stable and card is visible
      if (!isHidden && currentWeight !== null && weightStable) {
        displayedWeight = Math.round(Math.max(0, currentWeight));
      }
    } else {
      // Tag removed - clear hidden state so same tag can show when re-placed
      if (hiddenTagId) {
        displayedTagId = null;
        hiddenTagId = null;
        displayedWeight = null;
        justLinkedSpool = null;
      }
    }
  });
  // Auto-sync weight once when known spool first detected
  const handleCloseSpoolCard = () => {
    hiddenTagId = displayedTagId;
  };
  const handleLinkTagToSpool = async (spool: InventorySpool) => {
    if (!spoolmanSettings || !displayedTagId || currentTagId !== displayedTagId) return;
    const target = scanTarget;
    try {
      if (spoolmanMode) {
        const tag_uid = sbState.unknownTagUid || undefined;
        const tray_uuid =
          !sbState.unknownTagUid && sbState.unknownTrayUuid ? sbState.unknownTrayUuid : undefined;
        if (!tag_uid && !tray_uuid) {
          showToast(t('spoolman.linkFailed'), 'error');
          return;
        }
        const updated = await api.linkTagToSpoolmanSpool(spool.id, { tray_uuid, tag_uid });

        if (!updated) {
          showToast(t('spoolman.linkFailed'), 'error');
          return;
        }
        if (scanTarget === target) justLinkedSpool = updated;
        showToast(t('spoolman.linkSuccess'), 'success');
      } else {
        await api.linkTagToSpool(spool.id, {
          tag_uid: displayedTagId,
          tag_type: 'generic',
          data_origin: 'nfc_link',
        });
      }
      refetchSpools();
    } catch (e) {
      console.error('Failed to link tag:', e);
      showToast(t('spoolman.linkFailed'), 'error');
    } finally {
      if (scanTarget === target) showLinkModal = false;
    }
  };
  const handleQuickAddToInventory = async () => {
    if (!spoolmanSettings || quickAddBusy || !displayedTagId || currentTagId !== displayedTagId) return;
    const target = scanTarget;
    const tag_uid = sbState.unknownTagUid?.trim() || undefined;
    const tray_uuid = !tag_uid ? sbState.unknownTrayUuid?.trim() || undefined : undefined;
    const tag = tag_uid ?? tray_uuid;
    if (!tag || (spoolmanMode && (!/^[a-f0-9]+$/i.test(tag) || /^0+$/.test(tag) ||
        (tag_uid ? tag.length < 8 || tag.length > 30 : tag.length !== 32)))) {
      showToast(t('inventory.tagLinkFailed'), 'error');
      return;
    }
    quickAddBusy = true;
    try {
      const weight = liveWeight ?? displayedWeight;
      if (spoolmanMode) {
        const created = await api.createSpoolmanInventorySpool({
          material: 'PLA',
          subtype: null,
          color_name: null,
          rgba: null,
          extra_colors: null,
          effect_type: null,
          brand: null,
          label_weight: 1000,
          core_weight: 250,
          core_weight_catalog_id: null,
          weight_used: 0,
          slicer_filament: null,
          slicer_filament_name: null,
          nozzle_temp_min: null,
          nozzle_temp_max: null,
          note: null,
          added_full: null,
          last_used: null,
          encode_time: null,
          tag_uid: null,
          tray_uuid: null,
          data_origin: null,
          tag_type: null,
          cost_per_kg: null,
          last_scale_weight: weight !== null ? Math.round(weight) : null,
          last_weighed_at: weight !== null ? new Date().toISOString() : null,
          category: null,
          low_stock_threshold_pct: null,
        });
        try {
          await api.linkTagToSpoolmanSpool(created.id, { tag_uid, tray_uuid });
        } catch {
          showToast(`#${created.id} · ${t('inventory.tagLinkFailed')}`, 'error');
        }
      } else {
        await api.createSpool({
          material: 'PLA',
          subtype: null,
          color_name: null,
          rgba: null,
          extra_colors: null,
          effect_type: null,
          brand: null,
          label_weight: 1000,
          core_weight: 250,
          core_weight_catalog_id: null,
          weight_used: 0,
          slicer_filament: null,
          slicer_filament_name: null,
          nozzle_temp_min: null,
          nozzle_temp_max: null,
          note: null,
          added_full: null,
          last_used: null,
          encode_time: null,
          tag_uid: tag_uid ?? null,
          tray_uuid: tray_uuid ?? null,
          data_origin: 'spoolbuddy',
          tag_type: 'generic',
          cost_per_kg: null,
          last_scale_weight: weight !== null ? Math.round(weight) : null,
          last_weighed_at: weight !== null ? new Date().toISOString() : null,
          category: null,
          low_stock_threshold_pct: null,
        });
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      console.error('Failed to quick-add spool:', msg);
      showToast(msg || t('spoolbuddy.errors.quickAddFailed', 'Failed to add spool'), 'error');
    } finally {
      if (scanTarget === target) showQuickAddModal = false;
      quickAddBusy = false;
      refetchSpools();
    }
  };
  // For unknown tags, use live weight or stored displayed weight
  const useScaleWeight = $derived(
    currentWeight !== null &&
      (currentTagId === displayedTagId || (currentTagId === null && displayedTagId !== null)),
  );
  const liveWeight = $derived(useScaleWeight ? currentWeight : null);
  // Stats
  const totalSpools = $derived(spools.length);
  const materials = $derived(new Set(spools.map((s) => s.material)).size);
  const brands = $derived(new Set(spools.filter((s) => s.brand).map((s) => s.brand)).size);
</script>

<div class="h-full flex flex-col p-4">
  <div
    class="flex items-center gap-6 px-4 py-1.5 bg-zinc-800/50 rounded-xl border border-zinc-700/50 mb-3 shrink-0"
  >
    <div class="flex items-center gap-2">
      <span class="text-xl font-bold text-zinc-100">{totalSpools}</span>
      <span class="text-sm text-zinc-500">{t('spoolbuddy.inventory.spools', 'Spools')}</span>
    </div>
    <div class="w-px h-5 bg-zinc-700"></div>
    <div class="flex items-center gap-2">
      <span class="text-xl font-bold text-zinc-100">{materials}</span>
      <span class="text-sm text-zinc-500">{t('spoolbuddy.inventory.materials', { count: materials })}</span>
    </div>
    <div class="w-px h-5 bg-zinc-700"></div>
    <div class="flex items-center gap-2">
      <span class="text-xl font-bold text-zinc-100">{brands}</span>
      <span class="text-sm text-zinc-500">{t('spoolbuddy.inventory.brands', { count: brands })}</span>
    </div>
  </div>

  <div class="flex-1 flex gap-4 min-h-0">
    <div class="w-5/12 flex flex-col min-h-0">
      <div class="border border-dashed border-zinc-700/50 rounded-xl p-4">
        <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-3">
          {t('spoolbuddy.dashboard.device', 'Device')}
        </h2>
        <div class="space-y-2.5">
          <div class="flex items-center gap-3">
            <div
              class={`w-2.5 h-2.5 rounded-full ${sbState.deviceOnline ? 'bg-green-500' : 'bg-red-500'}`}
            ></div>
            <span class="text-base text-zinc-400">
              {sbState.deviceOnline
                ? t('spoolbuddy.status.online', 'Online')
                : t('spoolbuddy.status.offline', 'Disconnected')}
            </span>
          </div>

          <div class="flex items-center justify-between p-3 bg-zinc-800/50 rounded-lg">
            <div class="flex items-center gap-2">
              <svg
                class={`w-4 h-4 ${sbState.deviceOnline ? 'text-green-500' : 'text-zinc-500'}`}
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  stroke-width="2"
                  d="M3 6l3 1m0 0l-3 9a5.002 5.002 0 006.001 0M6 7l3 9M6 7l6-2m6 2l3-1m-3 1l-3 9a5.002 5.002 0 006.001 0M18 7l3 9m-3-9l-6-2m0-2v2m0 16V5m0 16H9m3 0h3"
                />
              </svg>
              <span class="text-sm text-zinc-500">{t('spoolbuddy.spool.scaleWeight', 'Scale')}</span>
            </div>
            <span class="text-lg font-mono font-semibold text-zinc-100">
              {scaleDisplayValue !== null
                ? `${Math.abs(scaleDisplayValue) <= 20 ? 0 : Math.round(Math.max(0, scaleDisplayValue))}g`
                : '\u2014'}
            </span>
          </div>

          <div class="flex items-center justify-between p-3 bg-zinc-800/50 rounded-lg">
            <div class="flex items-center gap-2">
              <svg
                class={`w-4 h-4 ${sbState.deviceOnline ? 'text-green-500' : 'text-zinc-500'}`}
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  stroke-width="2"
                  d="M7 7h.01M7 3h5c.512 0 1.024.195 1.414.586l7 7a2 2 0 010 2.828l-7 7a2 2 0 01-2.828 0l-7-7A2 2 0 013 12V7a4 4 0 014-4z"
                />
              </svg>
              <span class="text-sm text-zinc-500">NFC</span>
            </div>
            <span class={`text-sm font-medium ${currentTagId ? 'text-green-500' : 'text-zinc-500'}`}>
              {currentTagId
                ? t('spoolbuddy.dashboard.tagDetected', 'Tag detected')
                : t('spoolbuddy.dashboard.noTag', 'No tag')}
            </span>
          </div>
        </div>
      </div>

      {#if printers.length > 0}<div class="mt-3 border border-dashed border-zinc-700/50 rounded-xl p-4">
          <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-2.5">
            {t('spoolbuddy.dashboard.printers', 'Printers')}
          </h2>
          <div class="flex flex-wrap gap-2 overflow-hidden">
            {#each printers as printer, i}
              {@const isOnline = statusQueries[i]?.data?.connected ?? false}
              <div
                class="flex items-center gap-1.5 px-2.5 py-1 bg-zinc-800/50 rounded-lg"
                title={`${printer.name} — ${isOnline ? 'Online' : 'Offline'}`}
              >
                <div
                  class={`w-2 h-2 rounded-full shrink-0 ${isOnline ? 'bg-green-500' : 'bg-zinc-600'}`}
                ></div>
                <span class="text-xs text-zinc-400 truncate max-w-[100px]">{printer.name}</span>
              </div>
            {/each}
          </div>

          {#if platesPending.length > 0}<div
              class="mt-2 flex flex-wrap gap-2"
              data-testid="plate-clear-section"
              aria-label={t('spoolbuddy.dashboard.plateReadyLabel', 'Plates ready to clear')}
            >
              {#each platesPending as { printer } (printer.id)}
                <button
                  type="button"
                  onclick={() => clearPlateMutation.mutate(printer.id)}
                  disabled={clearPlateMutation.isPending}
                  data-testid={`plate-clear-button-${printer.id}`}
                  title={t('spoolbuddy.dashboard.plateReady', 'Plate ready: {{name}}', {
                    name: printer.name,
                  })}
                  class="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-amber-500/10 hover:bg-amber-500/20 active:bg-amber-500/30 border border-amber-500/30 text-amber-200 transition-colors disabled:opacity-60 disabled:cursor-wait"
                >
                  <svg
                    class="w-3 h-3 shrink-0"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true"
                  >
                    <path d="M12 9v4" />
                    <path d="M12 17h.01" />
                    <path
                      d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"
                    />
                  </svg>
                  <span class="text-xs truncate max-w-[100px]">{printer.name}</span>
                  <span class="text-xs opacity-70" aria-hidden="true">·</span>
                  <span class="text-xs font-medium">
                    {t('spoolbuddy.dashboard.plateClearAction', 'Clear')}
                  </span>
                </button>
              {/each}
            </div>{/if}
        </div>{/if}
    </div>

    <div class="w-7/12 min-h-0">
      <div class="border border-dashed border-zinc-700/50 rounded-xl p-6 h-full flex flex-col">
        <h2 class="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-4 shrink-0">
          {t('spoolbuddy.dashboard.currentSpool', 'Current Spool')}
        </h2>
        <div class="flex-1 flex items-center justify-center min-h-0">
          {#if !sbState.deviceOnline}<DeviceOfflineState
            />{:else if effectiveModalSpool && displayedTagId && hiddenTagId !== displayedTagId}<SpoolInfoCard
              spool={{ ...effectiveModalSpool, tag_uid: displayedTagId }}
              scaleWeight={liveWeight ?? displayedWeight}
              onSyncWeight={() => refetchSpools()}
              onAssignToAms={() => (showAssignAmsModal = true)}
              isAssigned={isSpoolAssigned}
              onUnassignFromAms={isSpoolAssigned && effectiveModalSpool.id != null
                ? () => effectiveModalSpool && unassignSpoolMutation.mutate(effectiveModalSpool.id)
                : undefined}
              onClose={handleCloseSpoolCard}
            />{:else if currentTagId && displayedTagId && !displayedSpool && !sbState.matchedSpool && hiddenTagId !== displayedTagId}<UnknownTagCard
              tagUid={displayedTagId}
              scaleWeight={liveWeight ?? displayedWeight}
              onLinkSpool={untaggedSpools.length > 0 ? () => (showLinkModal = true) : undefined}
              onAddToInventory={() => (showQuickAddModal = true)}
              onClose={handleCloseSpoolCard}
            />{:else}<IdleSpool />{/if}
        </div>
      </div>
    </div>
  </div>

  {#if effectiveModalSpool && displayedTagId && showAssignAmsModal}<AssignToAmsModal
      isOpen={showAssignAmsModal}
      onClose={() => (showAssignAmsModal = false)}
      spool={effectiveModalSpool}
      printerId={selectedPrinterId}
      {spoolmanMode}
    />{/if}

  {#if displayedTagId && showLinkModal}<LinkSpoolModal
      isOpen={showLinkModal}
      onClose={() => (showLinkModal = false)}
      tagId={displayedTagId}
      {untaggedSpools}
      onLink={handleLinkTagToSpool}
    />{/if}

  {#if showQuickAddModal && displayedTagId}<div
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/60"
    >
      <div class="bg-zinc-800 rounded-2xl p-6 mx-4 max-w-sm w-full border border-zinc-700">
        <h3 class="text-lg font-semibold text-zinc-100 mb-3">
          {t('spoolbuddy.modal.addToInventory', 'Add to Inventory')}
        </h3>

        <div class="flex gap-2.5 p-3 bg-amber-500/10 border border-amber-500/20 rounded-lg mb-4">
          <svg
            class="w-5 h-5 text-amber-500 shrink-0 mt-0.5"
            fill="none"
            viewBox="0 0 24 24"
            stroke="currentColor"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="2"
              d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
            />
          </svg>
          <p class="text-sm text-amber-200/80">
            {t(
              'spoolbuddy.modal.quickAddHint',
              'For best results, add the spool in the Bambuddy web interface first (with material, color, brand), then use "Assign Spool" here to assign the NFC tag.',
            )}
          </p>
        </div>
        <p class="text-sm text-zinc-400 mb-1">
          {t(
            'spoolbuddy.modal.quickAddDesc',
            'This will create a basic PLA spool entry with this NFC tag. You can edit the details later in Bambuddy.',
          )}
        </p>
        <p class="text-xs text-zinc-500 font-mono mb-5">{displayedTagId}</p>
        <div class="flex gap-3">
          <button
            onclick={() => (showQuickAddModal = false)}
            class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
          >
            {t('common.cancel', 'Cancel')}
          </button>
          <button
            onclick={handleQuickAddToInventory}
            disabled={quickAddBusy}
            class="flex-1 px-4 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 disabled:opacity-50 transition-colors min-h-[44px]"
          >
            {quickAddBusy ? t('common.saving', 'Saving...') : t('spoolbuddy.modal.addAnyway', 'Add Anyway')}
          </button>
        </div>
      </div>
    </div>{/if}
</div>
