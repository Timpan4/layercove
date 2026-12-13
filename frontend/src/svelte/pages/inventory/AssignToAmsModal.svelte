<script lang="ts">
  import { createTimer } from './timer';
  import { queryKeys } from '../../../api/queryKeys';
  import { X, Loader2, CheckCircle, XCircle, Layers } from '@lucide/svelte';
  import { api, type InventorySpool, type PrinterStatus, type AMSTray } from '../../../api/client';
  import ConfirmModal from './ConfirmModal.svelte';
  import AmsUnitCard from './AmsUnitCard.svelte';
  import NozzleBadge from './NozzleBadge.svelte';
  import { getAmsName, trayColorToCSS, isTrayEmpty, type AmsThresholds } from './AmsUnitCardTypes';
  import { getFillBarColor } from '../../../utils/amsHelpers';
  import { getSwatchStyle } from '../../../utils/colors';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  // --- Material/profile mismatch helpers (pure functions, no component state) ---
  const normalizeValue = (value: string | undefined | null) => (value ?? '').trim().toUpperCase();

  function checkMaterialMatch(
    spoolMaterial: string | undefined | null,
    trayMaterial: string | undefined | null,
  ): 'exact' | 'partial' | 'none' {
    const normalizedSpool = normalizeValue(spoolMaterial);
    const normalizedTray = normalizeValue(trayMaterial);
    if (!normalizedSpool || !normalizedTray) return 'none';
    if (normalizedSpool === normalizedTray) return 'exact';
    if (normalizedTray.includes(normalizedSpool) || normalizedSpool.includes(normalizedTray)) {
      return 'partial';
    }
    return 'none';
  }

  function checkProfileMatch(
    spoolProfile: string | undefined | null,
    trayProfile: string | undefined | null,
  ): boolean {
    const normalizedSpoolProfile = normalizeValue(spoolProfile);
    const normalizedTrayProfile = normalizeValue(trayProfile);
    if (!normalizedSpoolProfile || !normalizedTrayProfile) return false;
    return normalizedSpoolProfile === normalizedTrayProfile;
  }

  interface AssignToAmsModalProps {
    isOpen: boolean;
    onClose: () => void;
    spool: Pick<InventorySpool, 'id' | 'material' | 'brand' | 'subtype' | 'color_name' | 'rgba'> &
      Partial<Pick<InventorySpool, 'slicer_filament_name' | 'slicer_filament'>>;
    printerId: number | null;
    spoolmanMode?: boolean;
  }
  let { isOpen, onClose, spool, printerId, spoolmanMode = false }: AssignToAmsModalProps = $props();
  const t = $derived($translations);
  const dismissTimer = createTimer();
  let statusMessage = $state.raw<string | null>(null);
  let statusType = $state.raw<'info' | 'success' | 'error' | null>(null);
  let showMismatchConfirm = $state.raw(false);
  // Profile-only mismatches no longer trigger the popup — the backend
  // pushes the spool's slicer profile to the AMS slot on every assign
  // anyway, so the warning was friction without benefit (#1552). Material
  // mismatch still warns because firmware can refuse a print when type
  // doesn't match.
  let mismatchDetails = $state.raw<{
    type: 'material' | 'partial' | 'material_profile' | 'partial_profile';
    spoolMaterial: string;
    trayMaterial: string;
    spoolProfile?: string;
    trayProfile?: string;
    location: string;
  } | null>(null);
  let pendingSlot = $state.raw<{ amsId: number; trayId: number } | null>(null);
  $effect(() => {
    dismissTimer.cancel();
    if (isOpen) {
      statusMessage = null;
      statusType = null;
      showMismatchConfirm = false;
      mismatchDetails = null;
      pendingSlot = null;
    }
  });
  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && !showMismatchConfirm && !isWaiting) onClose();
  };
  $effect(() => {
    if (isOpen) document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  });
  const statusQuery = createQuery<PrinterStatus>(() => ({
    queryKey: queryKeys.printerStatus(printerId),
    queryFn: () => api.getPrinterStatus(printerId!),
    enabled: isOpen && printerId !== null,
    refetchInterval: 5000,
  }));
  const { data: status } = $derived(statusQuery.current);
  const printerQuery = createQuery(() => ({
    queryKey: ['printer', printerId],
    queryFn: () => api.getPrinter(printerId!),
    enabled: isOpen && printerId !== null,
  }));
  const { data: printer } = $derived(printerQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: () => api.getSettings(),
    enabled: isOpen,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const assignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments', printerId],
    queryFn: () => api.getAssignments(printerId!),
    enabled: isOpen && printerId !== null,
    staleTime: 30 * 1000,
  }));
  const { data: assignments } = $derived(assignmentsQuery.current);
  const spoolmanAssignmentsQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments', printerId],
    queryFn: () => api.getSpoolmanSlotAssignments(printerId ?? undefined),
    enabled: isOpen && !!spoolmanMode && printerId !== null,
    staleTime: 30 * 1000,
  }));
  const { data: spoolmanAssignments = [] } = $derived(spoolmanAssignmentsQuery.current);
  const currentAssignment = $derived(
    spoolmanMode ? spoolmanAssignments.find((a) => a.spoolman_spool_id === spool.id) : undefined,
  );
  // Build fill-level override map from inventory assignments
  const fillOverrides = $derived.by(() => {
    const map: Record<string, number> = {};
    if (!assignments) return map;
    for (const a of assignments) {
      const sp = a.spool;
      if (sp && sp.label_weight > 0 && sp.weight_used != null) {
        const fill = Math.round((Math.max(0, sp.label_weight - sp.weight_used) / sp.label_weight) * 100);
        map[`${a.ams_id}-${a.tray_id}`] = fill;
      }
    }
    return map;
  });
  const amsThresholds: AmsThresholds | undefined = $derived(
    settings
      ? {
          humidityGood: Number(settings.ams_humidity_good) || 40,
          humidityFair: Number(settings.ams_humidity_fair) || 60,
          tempGood: Number(settings.ams_temp_good) || 28,
          tempFair: Number(settings.ams_temp_fair) || 35,
        }
      : undefined,
  );
  const isConnected = $derived(status?.connected ?? false);
  const amsUnits = $derived.by(() => status?.ams ?? []);
  const regularAms = $derived.by(() => amsUnits.filter((u) => !u.is_ams_ht));
  const htAms = $derived.by(() => amsUnits.filter((u) => u.is_ams_ht));
  const vtTrays = $derived.by(() =>
    [...(status?.vt_tray ?? [])].sort((a, b) => (a.id ?? 254) - (b.id ?? 254)),
  );
  const isDualNozzle = $derived(printer?.nozzle_count === 2 || status?.temperatures?.nozzle_2 !== undefined);
  let cachedAmsExtruderMap: Record<string, number> = {};
  $effect(() => {
    if (status?.ams_extruder_map && Object.keys(status.ams_extruder_map).length > 0) {
      cachedAmsExtruderMap = status.ams_extruder_map;
    }
  });
  const amsExtruderMap = $derived(
    status?.ams_extruder_map && Object.keys(status.ams_extruder_map).length > 0
      ? status.ams_extruder_map
      : cachedAmsExtruderMap,
  );
  const getNozzleSide = (amsId: number): 'L' | 'R' | null => {
    if (!isDualNozzle) return null;
    const mappedExtruderId = amsExtruderMap[String(amsId)];
    const normalizedId = amsId >= 128 ? amsId - 128 : amsId;
    const extruderId = mappedExtruderId !== undefined ? mappedExtruderId : normalizedId;
    return extruderId === 1 ? 'L' : 'R';
  };
  // Assign spool to AMS slot — single API call, backend handles both DB record
  // AND MQTT auto-configuration. When the target slot is currently empty, the
  // backend persists the assignment and skips the MQTT publish (firmware drops
  // it anyway); on_ams_change re-fires the full configuration when filament is
  // later inserted. The response's `pending_config` flag distinguishes that
  // from the immediate-apply path so we can adjust the success toast.
  const configureMutation = createMutation({
    mutationFn: async ({ amsId, trayId }: { amsId: number; trayId: number }) => {
      if (!printerId) throw new Error('No printer selected');

      if (spoolmanMode) {
        return await api.assignSpoolmanSlot({
          spoolman_spool_id: spool.id,
          printer_id: printerId,
          ams_id: amsId,
          tray_id: trayId,
        });
      }
      return await api.assignSpool({
        spool_id: spool.id,
        printer_id: printerId,
        ams_id: amsId,
        tray_id: trayId,
      });
    },
    onSuccess: (assignment) => {
      statusType = 'success';
      // pending_config only exists on SpoolAssignment (the local-inventory path);
      // the Spoolman path returns InventorySpool which always implies immediate apply.
      const pendingConfig = assignment && 'pending_config' in assignment && assignment.pending_config;
      if (pendingConfig) {
        statusMessage = t(
          'spoolbuddy.modal.assignPendingInsert',
          'Assigned. Slot will configure when you insert the spool.',
        );
      } else {
        statusMessage = t('spoolbuddy.modal.assignSuccess', 'Assigned!');
      }
      queryClient.invalidateQueries({ queryKey: ['spool-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['slotPresets'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      dismissTimer.schedule(() => onClose(), pendingConfig ? 2500 : 1500);
    },
    onError: (err) => {
      statusType = 'error';
      statusMessage =
        err instanceof Error ? err.message : t('spoolbuddy.modal.assignError', 'Failed to assign spool.');
    },
  });
  const isWaiting = $derived(configureMutation.isPending);
  const getTrayForSlot = (amsId: number, trayId: number): AMSTray | null => {
    if (amsId === 254 || amsId === 255) {
      const extTrayId = amsId === 254 ? 254 : 254 + trayId;
      return vtTrays.find((t) => (t.id ?? 254) === extTrayId) || null;
    }
    const unit = amsUnits.find((u) => u.id === amsId);
    return unit?.tray?.find((t) => t.id === trayId) || null;
  };
  const getSlotLocationLabel = (amsId: number, trayId: number): string => {
    if (amsId <= 3) return `${getAmsName(amsId)} ${t('ams.slot', 'Slot')} ${trayId + 1}`;
    if (amsId >= 128 && amsId <= 135) return getAmsName(amsId);
    if (amsId === 254) return t('printers.extL', 'Ext-L');
    return isDualNozzle ? t('printers.extR', 'Ext-R') : t('printers.ext', 'Ext');
  };
  const doAssign = (amsId: number, trayId: number) => {
    statusType = 'info';
    statusMessage = t('spoolbuddy.modal.assigning', 'Configuring slot...');
    configureMutation.mutate({ amsId, trayId });
  };
  const handleSlotClick = (amsId: number, trayId: number) => {
    if (isWaiting) return;

    if (!settings?.disable_filament_warnings) {
      const tray = getTrayForSlot(amsId, trayId);
      if (tray && !isTrayEmpty(tray)) {
        const trayMaterial = tray.tray_sub_brands || tray.tray_type || '';
        const materialMatchResult = checkMaterialMatch(spool.material, trayMaterial);
        const spoolProfile = spool.slicer_filament_name || spool.slicer_filament;
        const trayProfile = tray.tray_type || '';
        const profileMatches = checkProfileMatch(spoolProfile, trayProfile);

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

          const location = getSlotLocationLabel(amsId, trayId);
          pendingSlot = { amsId, trayId };
          mismatchDetails = {
            type: mismatchType,
            spoolMaterial: spool.material || '',
            trayMaterial: trayMaterial || '',
            spoolProfile: spoolProfile || undefined,
            trayProfile: trayProfile || undefined,
            location,
          };
          showMismatchConfirm = true;
          return;
        }
      }
    }

    doAssign(amsId, trayId);
  };
  const handleConfirmMismatch = () => {
    if (!pendingSlot) return;
    showMismatchConfirm = false;
    mismatchDetails = null;
    doAssign(pendingSlot.amsId, pendingSlot.trayId);
    pendingSlot = null;
  };
  // Build single-slot items (HT + External)
  const singleSlots = $derived.by(() => {
    const items: {
      key: string;
      label: string;
      amsId: number;
      trayId: number;
      tray: AMSTray;
      isEmpty: boolean;
      nozzleSide: 'L' | 'R' | null;
      effectiveFill: number | null;
    }[] = [];

    for (const unit of htAms) {
      const tray = unit.tray?.[0] || {
        id: 0,
        tray_color: null,
        tray_type: '',
        tray_sub_brands: null,
        tray_id_name: null,
        tray_info_idx: null,
        remain: -1,
        k: null,
        cali_idx: null,
        tag_uid: null,
        tray_uuid: null,
        nozzle_temp_min: null,
        nozzle_temp_max: null,
      };
      const invFill = fillOverrides[`${unit.id}-0`] ?? null;
      const amsFill = tray.remain != null && tray.remain >= 0 ? tray.remain : null;
      const resolvedInvFill = invFill === 0 && amsFill !== null && amsFill > 0 ? null : invFill;
      items.push({
        key: `ht-${unit.id}`,
        label: getAmsName(unit.id),
        amsId: unit.id,
        trayId: 0,
        tray,
        isEmpty: isTrayEmpty(tray),
        nozzleSide: getNozzleSide(unit.id),
        effectiveFill: resolvedInvFill ?? amsFill,
      });
    }

    for (const extTray of vtTrays) {
      const extTrayId = extTray.id ?? 254;
      const extSlotTrayId = extTrayId - 254;
      const extInvFill = fillOverrides[`255-${extSlotTrayId}`] ?? null;
      const extAmsFill = extTray.remain != null && extTray.remain >= 0 ? extTray.remain : null;
      const extResolvedInvFill =
        extInvFill === 0 && extAmsFill !== null && extAmsFill > 0 ? null : extInvFill;
      items.push({
        key: `ext-${extTrayId}`,
        label: isDualNozzle
          ? extTrayId === 254
            ? t('printers.extL', 'Ext-L')
            : t('printers.extR', 'Ext-R')
          : t('printers.ext', 'Ext'),
        amsId: 255,
        trayId: extSlotTrayId,
        tray: extTray,
        isEmpty: isTrayEmpty(extTray),
        nozzleSide: isDualNozzle ? (extTrayId === 254 ? 'L' : 'R') : null,
        effectiveFill: extResolvedInvFill ?? extAmsFill,
      });
    }

    return items;
  });
  const colorStyle = $derived(getSwatchStyle(spool.rgba));
</script>

{#if isOpen}
  <div class="fixed inset-0 z-[60] bg-bambu-dark flex flex-col">
    <div class="flex items-center justify-between px-5 py-3 border-b border-zinc-800 shrink-0">
      <div class="flex items-center gap-3 min-w-0">
        <div class="w-7 h-7 rounded-full shrink-0" use:styles={colorStyle}></div>
        <div class="min-w-0">
          <h2 class="text-sm font-semibold text-zinc-100 truncate">
            {t('spoolbuddy.modal.assignToAmsTitle', 'Assign to AMS')}
            <span class="font-normal text-zinc-500 ml-2">
              {spool.color_name || 'Unknown'} &bull; {spool.brand}
              {spool.material}{#if spool.subtype}{` ${spool.subtype}`}{/if}
            </span>
            <span class="text-[10px] font-mono text-zinc-500 ml-2 shrink-0">#{spool.id}</span>
          </h2>
        </div>
      </div>
      <button
        aria-label={t('common.close')}
        onclick={onClose}
        disabled={isWaiting}
        class="p-2 rounded-lg text-zinc-500 hover:text-zinc-300 hover:bg-zinc-800 transition-colors shrink-0 disabled:opacity-50"
        ><X class="w-5 h-5" />
      </button>
    </div>

    {#if statusMessage}<div
        class={`mx-5 mt-3 p-3 rounded-lg flex items-center gap-3 border shrink-0 ${
          statusType === 'info'
            ? 'bg-blue-500/10 border-blue-500/40'
            : statusType === 'success'
              ? 'bg-green-500/10 border-green-500/40'
              : 'bg-red-500/10 border-red-500/40'
        }`}
      >
        {#if statusType === 'info'}<Loader2 class="w-4 h-4 text-blue-400 animate-spin shrink-0" />{/if}
        {#if statusType === 'success'}<CheckCircle class="w-4 h-4 text-green-400 shrink-0" />{/if}
        {#if statusType === 'error'}<XCircle class="w-4 h-4 text-red-400 shrink-0" />{/if}
        <span
          class={`text-sm ${
            statusType === 'info'
              ? 'text-blue-300'
              : statusType === 'success'
                ? 'text-green-300'
                : 'text-red-300'
          }`}>{statusMessage}</span
        >
      </div>{/if}

    <div class="flex-1 flex flex-col gap-3 p-4 min-h-0 overflow-y-auto">
      {#if !isConnected && printerId}<div class="flex-1 flex items-center justify-center">
          <div class="text-center text-white/50">
            <p class="text-lg mb-2">{t('spoolbuddy.ams.printerDisconnected', 'Printer disconnected')}</p>
          </div>
        </div>{:else if amsUnits.length === 0 && vtTrays.length === 0}<div
          class="flex-1 flex items-center justify-center"
        >
          <div class="text-center text-white/50">
            <Layers class="w-12 h-12 mx-auto mb-3 opacity-50" />
            <p class="text-lg mb-2">{t('spoolbuddy.ams.noData', 'No AMS detected')}</p>
            <p class="text-sm">{t('spoolbuddy.ams.connectAms', 'Connect an AMS to see filament slots')}</p>
          </div>
        </div>{:else}
        {#if regularAms.length > 0}<div class="grid grid-cols-1 md:grid-cols-2 gap-3 flex-1 min-h-0">
            {#each regularAms as unit (unit.id)}
              <AmsUnitCard
                {unit}
                activeSlot={currentAssignment?.ams_id === unit.id
                  ? (currentAssignment.tray_id ?? null)
                  : null}
                onConfigureSlot={(_amsId, trayId) => handleSlotClick(unit.id, trayId)}
                {isDualNozzle}
                nozzleSide={getNozzleSide(unit.id)}
                thresholds={amsThresholds}
                {fillOverrides}
              />
            {/each}
          </div>{/if}

        {#if singleSlots.length > 0}<div class="flex gap-2 shrink-0">
            {#each singleSlots as { key, label, amsId, trayId, tray, isEmpty, nozzleSide, effectiveFill } (key)}
              {@const color = trayColorToCSS(tray.tray_color)}
              {@const isActive =
                !!currentAssignment &&
                currentAssignment.ams_id === amsId &&
                currentAssignment.tray_id === trayId}
              <button
                type="button"
                onclick={() => handleSlotClick(amsId, trayId)}
                class={`bg-bambu-dark-secondary rounded-lg px-3 py-2 cursor-pointer hover:bg-bambu-dark-secondary/80 transition-all flex items-center gap-2 ${
                  isActive ? 'ring-2 ring-bambu-green' : ''
                } ${isWaiting ? 'opacity-50 pointer-events-none' : ''}`}
              >
                <div class="relative w-10 h-10 shrink-0">
                  {#if isEmpty}<div
                      class="w-full h-full rounded-full border-2 border-dashed border-gray-500 flex items-center justify-center"
                    >
                      <div class="w-1.5 h-1.5 rounded-full bg-gray-600"></div>
                    </div>{:else}<svg viewBox="0 0 56 56" class="w-full h-full">
                      <circle cx="28" cy="28" r="26" fill={color} />
                      <circle
                        cx="28"
                        cy="28"
                        r="20"
                        fill={color}
                        use:styles={{ filter: 'brightness(0.85)' }}
                      />
                      <ellipse cx="20" cy="20" rx="6" ry="4" fill="white" opacity="0.3" />
                      <circle cx="28" cy="28" r="8" fill="#2d2d2d" />
                      <circle cx="28" cy="28" r="5" fill="#1a1a1a" />
                    </svg>{/if}
                </div>
                <div class="min-w-0">
                  <div class="flex items-center gap-1">
                    <span class="text-xs text-white/50 font-medium">{label}</span>
                    {#if nozzleSide}<NozzleBadge side={nozzleSide} />{/if}
                  </div>
                  <div class="text-sm text-white/80 truncate">
                    {isEmpty ? 'Empty' : tray.tray_type || '?'}
                  </div>
                </div>
                {#if !isEmpty && effectiveFill != null && effectiveFill >= 0}<div
                    class="w-1.5 h-8 bg-bambu-dark-tertiary rounded-full overflow-hidden shrink-0 flex flex-col-reverse"
                  >
                    <div
                      class="w-full rounded-full"
                      use:styles={{
                        height: `${effectiveFill}%`,
                        backgroundColor: getFillBarColor(effectiveFill),
                      }}
                    ></div>
                  </div>{/if}
              </button>
            {/each}
          </div>{/if}
      {/if}
    </div>

    <div class="flex justify-end gap-3 px-5 py-3 border-t border-zinc-800 shrink-0">
      <button
        onclick={onClose}
        disabled={isWaiting}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors min-h-[44px] disabled:opacity-50"
      >
        {statusType === 'success'
          ? t('spoolbuddy.dashboard.close', 'Close')
          : t('spoolbuddy.modal.cancel', 'Cancel')}
      </button>
    </div>
  </div>
  {#if showMismatchConfirm && mismatchDetails}{@const { message } = (() => {
      let message = '';
      if (mismatchDetails.type === 'material') {
        message = t('inventory.assignMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: mismatchDetails.location,
        });
      } else if (mismatchDetails.type === 'partial') {
        message = t('inventory.assignPartialMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: mismatchDetails.location,
        });
      } else if (mismatchDetails.type === 'material_profile') {
        message = `${t('inventory.assignMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: mismatchDetails.location,
        })}\n\n${t('inventory.assignProfileMismatchMessage', {
          spoolProfile: mismatchDetails.spoolProfile || t('common.unknown'),
          trayProfile: mismatchDetails.trayProfile || t('common.unknown'),
          location: mismatchDetails.location,
        })}`;
      } else if (mismatchDetails.type === 'partial_profile') {
        message = `${t('inventory.assignPartialMismatchMessage', {
          spoolMaterial: mismatchDetails.spoolMaterial,
          trayMaterial: mismatchDetails.trayMaterial,
          location: mismatchDetails.location,
        })}\n\n${t('inventory.assignProfileMismatchMessage', {
          spoolProfile: mismatchDetails.spoolProfile || t('common.unknown'),
          trayProfile: mismatchDetails.trayProfile || t('common.unknown'),
          location: mismatchDetails.location,
        })}`;
      }
      message = `${message}\n\n${t('inventory.assignReconfigureNote')}`;
      return { message };
    })()}
    <ConfirmModal overlayZIndex="z-[110]"
      title={t('inventory.assignMismatchTitle')}
      {message}
      confirmText={t('inventory.assignMismatchConfirm')}
      variant="warning"
      isLoading={configureMutation.isPending}
      onConfirm={handleConfirmMismatch}
      onCancel={() => {
        if (!configureMutation.isPending) {
          showMismatchConfirm = false;
          pendingSlot = null;
          mismatchDetails = null;
        }
      }}
    />{/if}
{/if}
