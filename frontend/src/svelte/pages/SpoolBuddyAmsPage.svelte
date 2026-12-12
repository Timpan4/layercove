<script lang="ts">
  import { dismissOutside } from './inventory/dialog';
  import { queryKeys } from '../../api/queryKeys';
  import { Layers, Settings2, Package, Unlink, Link2, X } from '@lucide/svelte';
  import { api, type PrinterStatus, type AMSTray, type SpoolAssignment } from '../../api/client';
  import {
    getGlobalTrayId,
    getFillBarColor,
    getSpoolmanFillLevel,
    computeEffectiveFill,
    computeExtActive,
    getFallbackSpoolTag,
    formatSlotLabel,
    isBambuLabSpool,
  } from '../../utils/amsHelpers';
  import { getSwatchStyle } from '../../utils/colors';
  import AmsUnitCard from './inventory/AmsUnitCard.svelte';
  import HumidityIndicator from './inventory/HumidityIndicator.svelte';
  import TemperatureIndicator from './inventory/TemperatureIndicator.svelte';
  import NozzleBadge from './inventory/NozzleBadge.svelte';
  import { getAmsName, trayColorToCSS, isTrayEmpty, type AmsThresholds } from './inventory/AmsUnitCardTypes';
  import ConfigureAmsSlotModal from './inventory/ConfigureAmsSlotModal.svelte';
  import AssignSpoolModal from './inventory/AssignSpoolModal.svelte';
  import LinkSpoolModal from './inventory/LinkSpoolModal.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import { showToast } from '../toast.svelte';
  import { kiosk } from './inventory/kiosk.svelte';
  import { styles } from './inventory/styles';
  import { t as translations } from '../i18n';

  function mapModelCode(ssdpModel: string | null): string {
    if (!ssdpModel) return '';
    const modelMap: Record<string, string> = {
      O1D: 'H2D',
      O1E: 'H2D Pro',
      O2D: 'H2D Pro',
      O1C: 'H2C',
      O1C2: 'H2C',
      O1S: 'H2S',
      'BL-P001': 'X1C',
      'BL-P002': 'X1',
      'BL-P003': 'X1E',
      N6: 'X2D',
      N9: 'A2L',
      C11: 'P1S',
      C12: 'P1P',
      C13: 'P2S',
      N2S: 'A1',
      N1: 'A1 Mini',
      X1C: 'X1C',
      X1: 'X1',
      X1E: 'X1E',
      X2D: 'X2D',
      P1S: 'P1S',
      P1P: 'P1P',
      P2S: 'P2S',
      A1: 'A1',
      'A1 Mini': 'A1 Mini',
      A2L: 'A2L',
      H2D: 'H2D',
      'H2D Pro': 'H2D Pro',
      H2C: 'H2C',
      H2S: 'H2S',
    };
    return modelMap[ssdpModel] || ssdpModel;
  }

  const selectedPrinterId = $derived(kiosk.selectedPrinterId);
  function setAlert(alert: typeof kiosk.alert) {
    kiosk.alert = alert;
  }
  const t = $derived($translations);
  const statusQuery = createQuery<PrinterStatus>(() => ({
    queryKey: queryKeys.printerStatus(selectedPrinterId),
    queryFn: () => api.getPrinterStatus(selectedPrinterId!),
    enabled: selectedPrinterId !== null,
    staleTime: 30 * 1000,
  }));
  const { data: status } = $derived(statusQuery.current);
  const printerQuery = createQuery(() => ({
    queryKey: ['printer', selectedPrinterId],
    queryFn: () => api.getPrinter(selectedPrinterId!),
    enabled: selectedPrinterId !== null,
    staleTime: 60 * 1000,
  }));
  const { data: printer } = $derived(printerQuery.current);
  const slotPresetsQuery = createQuery(() => ({
    queryKey: ['slotPresets', selectedPrinterId],
    queryFn: () => api.getSlotPresets(selectedPrinterId!),
    enabled: selectedPrinterId !== null,
    staleTime: 2 * 60 * 1000,
  }));
  const { data: slotPresets } = $derived(slotPresetsQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: () => api.getSettings(),
    staleTime: 5 * 60 * 1000,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  // Fetch Spoolman status to enable fill-level chain
  const spoolmanStatusQuery = createQuery(() => ({
    queryKey: ['spoolman-status'],
    queryFn: api.getSpoolmanStatus,
    staleTime: 60 * 1000,
  }));
  const { data: spoolmanStatus } = $derived(spoolmanStatusQuery.current);
  const spoolmanEnabled = $derived(spoolmanStatus?.enabled && spoolmanStatus?.connected);
  // Fetch linked spools map (tag -> spool info) for Spoolman fill levels
  const linkedSpoolsDataQuery = createQuery(() => ({
    queryKey: ['linked-spools'],
    queryFn: api.getLinkedSpools,
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: linkedSpoolsData } = $derived(linkedSpoolsDataQuery.current);
  const linkedSpools = $derived(linkedSpoolsData?.linked);
  // Fetch all Spoolman slot assignments + spool metadata so the fill-bar
  // and the Link/Unlink button reflect slot-assigned-only Spoolman spools
  // (spools assigned to a slot via AssignToAmsModal but not tag-linked).
  // Without these, AmsUnitCard shows an empty fill bar and the Link button
  // stays active even though the slot is occupied.
  const spoolmanSlotAssignmentsAllQuery = createQuery(() => ({
    queryKey: ['spoolman-slot-assignments-all'],
    queryFn: () => api.getSpoolmanSlotAssignments(),
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: spoolmanSlotAssignmentsAll = [] } = $derived(spoolmanSlotAssignmentsAllQuery.current);
  const spoolmanInventorySpoolsCacheQuery = createQuery(() => ({
    queryKey: ['spoolman-inventory-spools', 'active'],
    queryFn: () => api.getSpoolmanInventorySpools(false),
    enabled: !!spoolmanEnabled,
    staleTime: 30 * 1000,
  }));
  const { data: spoolmanInventorySpoolsCache = [] } = $derived(spoolmanInventorySpoolsCacheQuery.current);
  const assignmentsQuery = createQuery(() => ({
    queryKey: ['spool-assignments', selectedPrinterId],
    queryFn: () => api.getAssignments(selectedPrinterId!),
    enabled: selectedPrinterId !== null,
    staleTime: 30 * 1000,
  }));
  const { data: assignments } = $derived(assignmentsQuery.current);
  // Build fill-level override map from inventory assignments
  // Key: "amsId-trayId", Value: fill percentage (0-100)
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
  // Look up Spoolman fill level for a given tray
  const printerSerial = $derived(printer?.serial_number ?? '');
  const getSpoolmanFillForSlot = (amsId: number, trayId: number, tray: AMSTray | null): number | null => {
    // Stage 1: slot-assigned Spoolman spool. The user's explicit, recent
    // action — must outrank the tag-link to avoid #1457, where a non-RFID
    // slot's deterministic fallback tag stayed bound to the previous spool
    // in Spoolman's extra.tag and the fill bar reported the old (stale)
    // spool's remaining weight instead of the freshly assigned one.
    if (
      selectedPrinterId !== null &&
      spoolmanSlotAssignmentsAll.length &&
      spoolmanInventorySpoolsCache.length
    ) {
      const slotAssign = spoolmanSlotAssignmentsAll.find(
        (a) => a.printer_id === selectedPrinterId && a.ams_id === amsId && a.tray_id === trayId,
      );
      if (slotAssign) {
        const spool = spoolmanInventorySpoolsCache.find((s) => s.id === slotAssign.spoolman_spool_id);
        if (spool && (spool.label_weight ?? 0) > 0) {
          return Math.round((Math.max(0, spool.label_weight - spool.weight_used) / spool.label_weight) * 100);
        }
      }
    }
    // Stage 2: tag-linked spool (linkedSpools map keyed by tag/UUID).
    if (linkedSpools && printerSerial) {
      const tag = (
        tray?.tray_uuid ||
        tray?.tag_uid ||
        getFallbackSpoolTag(printerSerial, amsId, trayId)
      )?.toUpperCase();
      const linkedSpool = tag ? linkedSpools[tag] : undefined;
      const tagFill = getSpoolmanFillLevel(linkedSpool);
      if (tagFill !== null) return tagFill;
    }
    return null;
  };
  const isConnected = $derived(status?.connected ?? false);
  // Cache AMS data per printer to prevent it disappearing on idle/offline printers
  let cachedAmsData: Record<number, PrinterStatus['ams']> = {};
  $effect(() => {
    if (selectedPrinterId && status?.ams && status.ams.length > 0) {
      cachedAmsData[selectedPrinterId] = status.ams;
    }
  });
  const amsUnits = $derived.by(() => {
    const live = status?.ams;
    if (live && live.length > 0) return live;
    return (selectedPrinterId ? cachedAmsData[selectedPrinterId] : null) ?? [];
  });
  const regularAms = $derived.by(() => amsUnits.filter((u) => !u.is_ams_ht));
  const htAms = $derived.by(() => amsUnits.filter((u) => u.is_ams_ht));
  // Build Spoolman fill-level override map for regular AMS cards
  const spoolmanFillOverrides = $derived.by(() => {
    const map: Record<string, number> = {};
    if (!spoolmanEnabled) return map;
    for (const unit of regularAms) {
      for (let i = 0; i < 4; i++) {
        const tray = unit.tray?.find((slot) => slot.id === i);
        const fill = getSpoolmanFillForSlot(unit.id, i, tray && !isTrayEmpty(tray) ? tray : null);
        if (fill !== null) map[`${unit.id}-${i}`] = fill;
      }
    }
    return map;
  });
  // Cache tray_now to prevent flickering when undefined values come in
  // Valid tray IDs: 0-253 for AMS, 254 for external spool
  // tray_now=255 means "no tray loaded" (Bambu protocol sentinel) — never active
  const traysByPrinter = new Map<number, number>();
  const currentTrayNow = $derived(status?.tray_now);
  $effect.pre(() => {
    if (selectedPrinterId === null || currentTrayNow === undefined) return;
    if (currentTrayNow === 255) traysByPrinter.delete(selectedPrinterId);
    else traysByPrinter.set(selectedPrinterId, currentTrayNow);
  });
  const effectiveTrayNow = $derived(
    selectedPrinterId === null || currentTrayNow === 255 ? undefined
      : currentTrayNow ?? traysByPrinter.get(selectedPrinterId),
  );
  const isDualNozzle = $derived(printer?.nozzle_count === 2 || status?.temperatures?.nozzle_2 !== undefined);
  const vtTrays = $derived.by(() =>
    [...(status?.vt_tray ?? [])].sort((a, b) => (a.id ?? 254) - (b.id ?? 254)),
  );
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
  // Cache ams_extruder_map to prevent L/R indicators bouncing on updates
  const extrudersByPrinter = new Map<number, Record<string, number>>();
  const liveMap = $derived(status?.ams_extruder_map);
  $effect.pre(() => {
    if (selectedPrinterId !== null && liveMap && Object.keys(liveMap).length) {
      extrudersByPrinter.set(selectedPrinterId, liveMap);
    }
  });
  const amsExtruderMap = $derived(
    liveMap && Object.keys(liveMap).length ? liveMap :
      (selectedPrinterId !== null ? extrudersByPrinter.get(selectedPrinterId) : undefined) ?? {},
  );
  const getNozzleSide = (amsId: number): 'L' | 'R' | null => {
    if (!isDualNozzle) return null;
    const mappedExtruderId = amsExtruderMap[String(amsId)];
    const normalizedId = amsId >= 128 ? amsId - 128 : amsId;
    const extruderId = mappedExtruderId !== undefined ? mappedExtruderId : normalizedId;
    // extruder 0 = right, 1 = left
    return extruderId === 1 ? 'L' : 'R';
  };
  let configureSlotModal = $state.raw<{
    amsId: number;
    trayId: number;
    trayCount: number;
    trayType?: string;
    trayColor?: string;
    traySubBrands?: string;
    trayInfoIdx?: string;
    extruderId?: number;
    caliIdx?: number | null;
    savedPresetId?: string;
  } | null>(null);
  // Slot action picker: shown before opening configure or assign modal
  let slotActionPicker = $state.raw<{
    amsId: number;
    trayId: number;
    trayCount: number;
    tray: AMSTray | null;
    trayType?: string;
    trayColor?: string;
    traySubBrands?: string;
    trayInfoIdx?: string;
    extruderId?: number;
    caliIdx?: number | null;
    savedPresetId?: string;
    location: string;
  } | null>(null);
  // Assign spool modal state (inventory)
  let assignSpoolModal = $state.raw<{
    printerId: number;
    amsId: number;
    trayId: number;
    trayInfo: { type: string; material?: string; profile?: string; color: string; location: string };
  } | null>(null);
  // Link spool modal state (Spoolman)
  let linkSpoolModal = $state.raw<{
    tagUid: string;
    trayUuid: string;
    printerId: number;
    amsId: number;
    trayId: number;
  } | null>(null);
  $effect.pre(() => {
    void selectedPrinterId;
    slotActionPicker = null;
    configureSlotModal = null;
    assignSpoolModal = null;
    linkSpoolModal = null;
  });
  const getAssignment = (amsId: number, trayId: number): SpoolAssignment | undefined => {
    return assignments?.find((a) => a.ams_id === Number(amsId) && a.tray_id === Number(trayId));
  };
  const getLinkedSpool = (amsId: number, trayId: number, tray: AMSTray | null) => {
    if (!linkedSpools || !printerSerial) return undefined;
    const tag = (
      tray?.tray_uuid ||
      tray?.tag_uid ||
      getFallbackSpoolTag(printerSerial, amsId, trayId)
    )?.toUpperCase();
    return tag ? linkedSpools[tag] : undefined;
  };
  const unassignMutation = createMutation({
    mutationFn: ({ printerId, amsId, trayId }: { printerId: number; amsId: number; trayId: number }) =>
      api.unassignSpool(printerId, amsId, trayId),
    onSuccess: () => {
      // Two cache-key shapes coexist for spool assignments: this page and a
      // few SpoolBuddy components key by printerId, while AssignSpoolModal
      // (and most of Bambuddy) keys without it. Both must be invalidated
      // here, otherwise after a SpoolBuddy unassign the modal opens with a
      // stale assignments list, sees the just-freed spool as still taken,
      // filters it out, and shows "no spools available" — even though it's
      // sitting in inventory ready to re-assign (#1133 follow-up).
      queryClient.invalidateQueries({ queryKey: ['spool-assignments', selectedPrinterId] });
      queryClient.invalidateQueries({ queryKey: ['spool-assignments'] });
      showToast(t('inventory.unassignSuccess', 'Spool unassigned'), 'success');
      slotActionPicker = null;
    },
  });
  const unlinkSpoolMutation = createMutation({
    mutationFn: (spoolId: number) => api.unlinkSpool(spoolId),
    onSuccess: (result) => {
      showToast(t('spoolman.unlinkSuccess') || result?.message, 'success');
      queryClient.invalidateQueries({ queryKey: ['linked-spools'] });
      queryClient.invalidateQueries({ queryKey: ['unlinked-spools'] });
      // The API also removes the Spoolman slot assignment,
      // so invalidate every cache that depends on slot assignments. Without
      // these PrintersPage / InventoryPage / SpoolBuddyDashboard keep showing
      // the spool as still assigned for ~30s until refetchInterval kicks in.
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
      slotActionPicker = null;
    },
    onError: (error: Error) => {
      showToast(error.message || t('spoolman.unlinkFailed'), 'error');
    },
  });
  // Unassign a Spoolman spool from an AMS slot (slot-only assignment, no tag link).
  // Distinct from unlinkSpoolMutation, which also clears the tag binding via
  // /spoolman/spools/<id>/unlink. This one only deletes the SpoolmanSlotAssignment
  // row so the spool remains tag-linked (if it was) but is no longer bound to a slot.
  const unassignSpoolmanSlotMutation = createMutation({
    mutationFn: (spoolmanSpoolId: number) => api.unassignSpoolmanSlot(spoolmanSpoolId),
    onSuccess: () => {
      showToast(t('inventory.unassignSuccess', 'Spool unassigned'), 'success');
      // Invalidate every query that filters or counts spools by slot-assignment
      // state, otherwise re-opening LinkSpoolModal right after an unassign
      // shows a stale list that still treats the freed spool as taken.
      // unlinkSpoolMutation does the same set — keep them aligned so both
      // unbind paths refresh the same caches.
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments-all'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
      queryClient.invalidateQueries({ queryKey: ['unlinked-spools'] });
      queryClient.invalidateQueries({ queryKey: ['linked-spools'] });
      slotActionPicker = null;
    },
    onError: (error: Error) => {
      showToast(error.message || t('inventory.assignFailed', 'Failed to unassign spool'), 'error');
    },
  });
  const getActiveSlotForAms = (amsId: number): number | null => {
    if (effectiveTrayNow === undefined) return null;
    if (amsId <= 3) {
      const activeAmsId = Math.floor(effectiveTrayNow / 4);
      if (activeAmsId === amsId) return effectiveTrayNow % 4;
    }
    if (amsId >= 128 && amsId <= 135) {
      // AMS-HT: global tray ID equals the AMS unit ID itself (128, 129, ...)
      if (effectiveTrayNow === getGlobalTrayId(amsId, 0, false)) return 0;
    }
    return null;
  };
  const handleAmsSlotClick = (amsId: number, trayId: number, tray: AMSTray | null) => {
    const globalTrayId = getGlobalTrayId(amsId, trayId, false);
    const slotPreset = slotPresets?.[globalTrayId];
    const mappedExtruderId = amsExtruderMap[String(amsId)];
    const normalizedId = amsId >= 128 ? amsId - 128 : amsId;
    const extruderId = mappedExtruderId !== undefined ? mappedExtruderId : normalizedId;
    const slotData = {
      amsId,
      trayId,
      trayCount: tray ? (amsId >= 128 ? 1 : 4) : 4,
      tray,
      trayType: tray?.tray_type || undefined,
      trayColor: tray?.tray_color || undefined,
      traySubBrands: tray?.tray_sub_brands || undefined,
      trayInfoIdx: tray?.tray_info_idx || undefined,
      extruderId: isDualNozzle ? extruderId : undefined,
      caliIdx: tray?.cali_idx,
      savedPresetId: slotPreset?.preset_id,
      location: `${getAmsName(amsId)} Slot ${trayId + 1}`,
    };

    slotActionPicker = slotData;
  };
  const handleExtSlotClick = (extTray: AMSTray) => {
    const extTrayId = extTray.id ?? 254;
    const slotTrayId = extTrayId - 254;
    const extSlotPreset = slotPresets?.[255 * 4 + slotTrayId];
    const slotData = {
      amsId: 255,
      trayId: slotTrayId,
      trayCount: 1,
      tray: isTrayEmpty(extTray) ? null : extTray,
      trayType: extTray.tray_type || undefined,
      trayColor: extTray.tray_color || undefined,
      traySubBrands: extTray.tray_sub_brands || undefined,
      trayInfoIdx: extTray.tray_info_idx || undefined,
      extruderId: isDualNozzle ? (extTrayId === 254 ? 1 : 0) : undefined,
      caliIdx: extTray.cali_idx,
      savedPresetId: extSlotPreset?.preset_id,
      location: isDualNozzle ? (extTrayId === 254 ? 'Ext-L' : 'Ext-R') : 'External',
    };

    slotActionPicker = slotData;
  };
  const openConfigureFromPicker = () => {
    if (!slotActionPicker) return;
    const { tray, location, ...configData } = slotActionPicker;
    slotActionPicker = null;
    configureSlotModal = configData;
  };
  const openAssignFromPicker = () => {
    if (!slotActionPicker || !selectedPrinterId) return;
    const { amsId, trayId, trayType, trayColor, location } = slotActionPicker;
    slotActionPicker = null;
    assignSpoolModal = {
      printerId: selectedPrinterId,
      amsId,
      trayId,
      trayInfo: {
        type: trayType || '',
        material: trayType,
        color: trayColor?.slice(0, 6) || '',
        location,
      },
    };
  };
  const openLinkFromPicker = () => {
    if (!slotActionPicker || !selectedPrinterId) return;
    const { amsId, trayId, tray } = slotActionPicker;
    const linkTag =
      (
        tray?.tray_uuid ||
        tray?.tag_uid ||
        getFallbackSpoolTag(printerSerial, amsId, trayId)
      )?.toUpperCase() || '';
    slotActionPicker = null;
    linkSpoolModal = {
      tagUid: tray?.tag_uid || linkTag,
      trayUuid: tray?.tray_uuid || '',
      printerId: selectedPrinterId,
      amsId,
      trayId,
    };
  };
  const handleUnassignFromPicker = () => {
    if (!slotActionPicker || !selectedPrinterId) return;
    const { amsId, trayId } = slotActionPicker;
    unassignMutation.mutate({ printerId: selectedPrinterId, amsId, trayId });
  };
  // Set alert for low filament in status bar
  $effect(() => {
    if (!isConnected && selectedPrinterId) {
      setAlert({ type: 'warning', message: t('spoolbuddy.ams.printerDisconnected', 'Printer disconnected') });
      return;
    }
    for (const unit of amsUnits) {
      const trays = unit.tray || [];
      for (let i = 0; i < trays.length; i++) {
        const tray = trays[i];
        if (tray.remain !== null && tray.remain >= 0 && tray.remain < 15 && tray.tray_type) {
          const isExternal = unit.id === 254 || unit.id === 255;
          const isHt = !isExternal && unit.id >= 128;
          const slot = formatSlotLabel(unit.id, tray.id, isHt, isExternal);
          setAlert({
            type: 'warning',
            message: `Low Filament: ${tray.tray_type} (${slot}) - ${tray.remain}% remaining`,
          });
          return;
        }
      }
    }
    setAlert(null);
  });
  // Build list of single-slot items (AMS-HT + External) for compact rendering
  const singleSlots = $derived.by(() => {
    const items: {
      key: string;
      label: string;
      tray: AMSTray;
      isEmpty: boolean;
      isActive: boolean;
      temp?: number | null;
      humidity?: number | null;
      nozzleSide?: 'L' | 'R' | null;
      effectiveFill: number | null;
      onClick: () => void;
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
      // Fill level fallback chain: Spoolman → Inventory → AMS remain
      const spoolmanFill = getSpoolmanFillForSlot(unit.id, 0, isTrayEmpty(tray) ? null : tray);
      const invFill = fillOverrides[`${unit.id}-0`] ?? null;
      items.push({
        key: `ht-${unit.id}`,
        label: getAmsName(unit.id),
        tray,
        isEmpty: isTrayEmpty(tray),
        isActive: getActiveSlotForAms(unit.id) === 0,
        temp: unit.temp,
        humidity: unit.humidity,
        nozzleSide: getNozzleSide(unit.id),
        effectiveFill: computeEffectiveFill(spoolmanFill, tray.remain, invFill),
        onClick: () => handleAmsSlotClick(unit.id, 0, isTrayEmpty(tray) ? null : tray),
      });
    }

    for (const extTray of vtTrays) {
      const extTrayId = extTray.id ?? 254;
      const isExtActive = computeExtActive(effectiveTrayNow, isDualNozzle, extTrayId, status?.active_extruder);
      const extSlotTrayId = extTrayId - 254;
      // Fill level fallback chain: Spoolman → Inventory → AMS remain
      const extSpoolmanFill = getSpoolmanFillForSlot(
        255,
        extSlotTrayId,
        isTrayEmpty(extTray) ? null : extTray,
      );
      const extInvFill = fillOverrides[`255-${extSlotTrayId}`] ?? null;
      items.push({
        key: `ext-${extTrayId}`,
        label: isDualNozzle
          ? extTrayId === 254
            ? t('printers.extL', 'Ext-L')
            : t('printers.extR', 'Ext-R')
          : t('printers.ext', 'Ext'),
        tray: extTray,
        isEmpty: isTrayEmpty(extTray),
        isActive: isExtActive,
        nozzleSide: null,
        effectiveFill: computeEffectiveFill(extSpoolmanFill, extTray.remain, extInvFill),
        onClick: () => handleExtSlotClick(extTray),
      });
    }

    return items;
  });
</script>

<div class="h-full flex flex-col p-4">
  <div class="flex-1 min-h-0">
    {#if !selectedPrinterId}<div class="flex-1 flex items-center justify-center h-full">
        <div class="text-center text-white/50">
          <p class="text-lg mb-2">{t('spoolbuddy.ams.noPrinter', 'No printer selected')}</p>
          <p class="text-sm">{t('spoolbuddy.ams.selectPrinter', 'Select a printer from the top bar')}</p>
        </div>
      </div>{:else if !isConnected}<div class="flex-1 flex items-center justify-center h-full">
        <div class="text-center text-white/50">
          <p class="text-lg mb-2">{t('spoolbuddy.ams.printerDisconnected', 'Printer disconnected')}</p>
        </div>
      </div>{:else if amsUnits.length === 0 && vtTrays.length === 0}<div
        class="flex-1 flex items-center justify-center h-full"
      >
        <div class="text-center text-white/50">
          <Layers class="w-12 h-12 mx-auto mb-3 opacity-50" />
          <p class="text-lg mb-2">{t('spoolbuddy.ams.noData', 'No AMS detected')}</p>
          <p class="text-sm">{t('spoolbuddy.ams.connectAms', 'Connect an AMS to see filament slots')}</p>
        </div>
      </div>{:else}<div class="flex flex-col gap-3 h-full">
        <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
          {#each regularAms as unit (unit.id)}
            <AmsUnitCard
              {unit}
              activeSlot={getActiveSlotForAms(unit.id)}
              onConfigureSlot={handleAmsSlotClick}
              {isDualNozzle}
              nozzleSide={getNozzleSide(unit.id)}
              thresholds={amsThresholds}
              {fillOverrides}
              {spoolmanFillOverrides}
            />
          {/each}
        </div>

        {#if singleSlots.length > 0}<div class="grid grid-cols-2 md:grid-cols-4 gap-3">
            {#each singleSlots as { key, label, tray, isEmpty, isActive, temp, humidity, nozzleSide, effectiveFill, onClick } (key)}
              {@const color = trayColorToCSS(tray.tray_color)}
              <button
                type="button"
                class={`bg-bambu-dark-secondary rounded-lg px-3 py-2 cursor-pointer hover:bg-bambu-dark-secondary/80 transition-all flex items-center gap-3 ${isActive ? 'ring-2 ring-bambu-green' : ''}`}
                onclick={onClick}
              >
                <div class="relative w-10 h-10 flex-shrink-0">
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
                  {#if isActive}<div
                      class="absolute -bottom-0.5 left-1/2 -translate-x-1/2 w-1.5 h-1.5 bg-bambu-green rounded-full"
                    ></div>{/if}
                </div>

                <div class="min-w-0">
                  <div class="flex items-center gap-1">
                    <span class="text-xs text-white/50 font-medium truncate">{label}</span>
                    {#if nozzleSide}<NozzleBadge side={nozzleSide} />{/if}
                  </div>
                  <div class="text-sm text-white/80 truncate">
                    {isEmpty ? 'Empty' : tray.tray_type || '?'}
                  </div>
                  {#if temp != null || humidity != null}<div class="flex items-center gap-1.5">
                      {#if temp != null}<TemperatureIndicator
                          {temp}
                          goodThreshold={amsThresholds?.tempGood}
                          fairThreshold={amsThresholds?.tempFair}
                        />{/if}
                      {#if humidity != null}<HumidityIndicator
                          {humidity}
                          goodThreshold={amsThresholds?.humidityGood}
                          fairThreshold={amsThresholds?.humidityFair}
                        />{/if}
                    </div>{/if}
                </div>

                {#if !isEmpty && effectiveFill != null && effectiveFill >= 0}<div
                    class="w-1.5 h-8 bg-bambu-dark-tertiary rounded-full overflow-hidden flex-shrink-0 flex flex-col-reverse"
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
      </div>{/if}
  </div>
  {#if configureSlotModal && selectedPrinterId}<ConfigureAmsSlotModal
      isOpen={!!configureSlotModal}
      onClose={() => (configureSlotModal = null)}
      printerId={selectedPrinterId}
      slotInfo={configureSlotModal}
      printerModel={mapModelCode(printer?.model ?? null) || undefined}
      fullScreen
      onSuccess={() => {
        queryClient.invalidateQueries({ queryKey: ['slotPresets', selectedPrinterId] });
        queryClient.invalidateQueries({ queryKey: queryKeys.printerStatus(selectedPrinterId) });
      }}
    />{/if}

  {#if slotActionPicker && selectedPrinterId}{@const assignment = getAssignment(
      slotActionPicker.amsId,
      slotActionPicker.trayId,
    )}
    {@const linked = getLinkedSpool(slotActionPicker.amsId, slotActionPicker.trayId, slotActionPicker.tray)}
    {@const spoolmanAssign = spoolmanEnabled
      ? spoolmanSlotAssignmentsAll.find(
          (a) =>
            a.printer_id === selectedPrinterId &&
            a.ams_id === slotActionPicker?.amsId &&
            a.tray_id === slotActionPicker?.trayId,
        )
      : undefined}
    {@const spoolmanAssignedSpool = spoolmanAssign
      ? (spoolmanInventorySpoolsCache.find((s) => s.id === spoolmanAssign.spoolman_spool_id) ?? null)
      : null}
    <div class="fixed inset-0 z-50 flex items-center justify-center">
      <div
        class="absolute inset-0 bg-black/60 backdrop-blur-sm"
        use:dismissOutside={() => (slotActionPicker = null)}
      ></div>
      <div
        class="relative w-full max-w-sm mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl"
      >
        <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
          <div class="flex items-center gap-2">
            {#if slotActionPicker.trayColor}<span
                class="w-4 h-4 rounded-full border border-black/20"
                use:styles={{ backgroundColor: `#${slotActionPicker.trayColor.slice(0, 6)}` }}
              ></span>{/if}
            <h2 class="text-lg font-semibold text-white">{slotActionPicker.location}</h2>
            {#if slotActionPicker.traySubBrands}<span class="text-sm text-bambu-gray"
                >({slotActionPicker.traySubBrands})</span
              >{/if}
          </div>
          <button
            onclick={() => (slotActionPicker = null)}
            class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
          >
            <X class="w-5 h-5" />
          </button>
        </div>
        <div class="p-4 space-y-2">
          {#if !spoolmanEnabled && assignment?.spool}<div
              class="p-2.5 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary mb-3"
            >
              <p class="text-xs text-bambu-gray mb-1">{t('inventory.assignedSpool', 'Assigned spool')}</p>
              <div class="flex items-center gap-2">
                {#if assignment.spool.rgba}<span
                    class="w-3 h-3 rounded-full border border-black/20 flex-shrink-0"
                    use:styles={getSwatchStyle(assignment.spool.rgba)}
                  ></span>{/if}
                <span class="text-sm text-white">
                  {assignment.spool.brand ? `${assignment.spool.brand} ` : ''}{assignment.spool.material}
                  {assignment.spool.color_name ? ` - ${assignment.spool.color_name}` : ''}
                </span>
                <span class="text-[10px] font-mono text-zinc-500 shrink-0 ml-auto"
                  >#{assignment.spool.id}</span
                >
              </div>
            </div>{/if}

          {#if spoolmanEnabled && linked && !spoolmanAssign}<div
              class="p-2.5 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary mb-3"
            >
              <p class="text-xs text-bambu-gray mb-1">{t('spoolman.linkedSpool', 'Linked spool')}</p>
              <div class="flex items-center gap-2">
                <span class="text-sm text-white">
                  Spoolman #{linked.id}
                  {linked.remaining_weight != null ? ` (${Math.round(linked.remaining_weight)}g)` : ''}
                </span>
              </div>
            </div>{/if}
          {#if spoolmanEnabled && spoolmanAssignedSpool}<div
              class="p-2.5 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary mb-3"
            >
              <p class="text-xs text-bambu-gray mb-1">{t('inventory.assignedSpool', 'Assigned spool')}</p>
              <div class="flex items-center gap-2">
                {#if spoolmanAssignedSpool.rgba}<span
                    class="w-3 h-3 rounded-full border border-black/20 flex-shrink-0"
                    use:styles={getSwatchStyle(spoolmanAssignedSpool.rgba)}
                  ></span>{/if}
                <span class="text-sm text-white">
                  {spoolmanAssignedSpool.brand
                    ? `${spoolmanAssignedSpool.brand} `
                    : ''}{spoolmanAssignedSpool.material}
                  {spoolmanAssignedSpool.color_name ? ` - ${spoolmanAssignedSpool.color_name}` : ''}
                </span>
              </div>
            </div>{/if}
          <button
            onclick={openConfigureFromPicker}
            class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-bambu-blue transition-colors text-left"
          >
            <Settings2 class="w-5 h-5 text-bambu-blue flex-shrink-0" />
            <div>
              <p class="text-white font-medium">{t('configureAmsSlot.title')}</p>
              <p class="text-xs text-bambu-gray">
                {t('spoolbuddy.ams.configureDesc', 'Set filament preset, K-profile, and color')}
              </p>
            </div>
          </button>

          {#if !spoolmanEnabled}{#if isBambuLabSpool(slotActionPicker?.tray)}{:else if assignment}<button
                onclick={handleUnassignFromPicker}
                disabled={unassignMutation.isPending}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-amber-500 transition-colors text-left"
              >
                <Unlink class="w-5 h-5 text-amber-400 flex-shrink-0" />
                <div>
                  <p class="text-amber-400 font-medium">{t('inventory.unassignSpool', 'Unassign')}</p>
                  <p class="text-xs text-bambu-gray">
                    {t('spoolbuddy.ams.unassignDesc', 'Remove inventory spool from this slot')}
                  </p>
                </div>
              </button>{:else}<button
                onclick={openAssignFromPicker}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-bambu-green transition-colors text-left"
              >
                <Package class="w-5 h-5 text-bambu-green flex-shrink-0" />
                <div>
                  <p class="text-white font-medium">{t('inventory.assignSpool')}</p>
                  <p class="text-xs text-bambu-gray">
                    {t('spoolbuddy.ams.assignDesc', 'Track a spool from your inventory')}
                  </p>
                </div>
              </button>{/if}{/if}

          {#if spoolmanEnabled}{#if !spoolmanAssign && linked?.id}<button
                onclick={() => unlinkSpoolMutation.mutate(linked.id)}
                disabled={unlinkSpoolMutation.isPending}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-amber-500 transition-colors text-left active:opacity-50"
              >
                <Unlink class="w-5 h-5 text-amber-400 flex-shrink-0" />
                <div>
                  <p class="text-amber-400 font-medium">{t('inventory.unassignSpool')}</p>
                  <p class="text-xs text-bambu-gray">
                    {t('spoolbuddy.ams.unlinkDesc', 'Remove Spoolman link from this slot')}
                  </p>
                </div>
              </button>{:else if spoolmanAssign}<button
                onclick={() => unassignSpoolmanSlotMutation.mutate(spoolmanAssign.spoolman_spool_id)}
                disabled={unassignSpoolmanSlotMutation.isPending}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-amber-500 transition-colors text-left active:opacity-50"
              >
                <Unlink class="w-5 h-5 text-amber-400 flex-shrink-0" />
                <div>
                  <p class="text-amber-400 font-medium">{t('inventory.unassignSpool')}</p>
                  <p class="text-xs text-bambu-gray">
                    {t('spoolbuddy.ams.unassignDesc', 'Remove inventory spool from this slot')}
                  </p>
                </div>
              </button>{:else}<button
                onclick={openLinkFromPicker}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary hover:border-bambu-green transition-colors text-left"
              >
                <Link2 class="w-5 h-5 text-bambu-green flex-shrink-0" />
                <div>
                  <p class="text-white font-medium">{t('inventory.assignSpool')}</p>
                  <p class="text-xs text-bambu-gray">
                    {t('spoolbuddy.ams.linkDesc', 'Link a Spoolman spool to this slot')}
                  </p>
                </div>
              </button>{/if}{/if}
        </div>
      </div>
    </div>{/if}

  {#if assignSpoolModal}<AssignSpoolModal
      isOpen={!!assignSpoolModal}
      onClose={() => {
        assignSpoolModal = null;
        // Same dual-key invalidation as the unassign path — the AMS
        // status panel reads the printerId-keyed query while the
        // shared AssignSpoolModal reads the unkeyed one.
        queryClient.invalidateQueries({ queryKey: ['spool-assignments', selectedPrinterId] });
        queryClient.invalidateQueries({ queryKey: ['spool-assignments'] });
      }}
      printerId={assignSpoolModal.printerId}
      amsId={assignSpoolModal.amsId}
      trayId={assignSpoolModal.trayId}
      trayInfo={assignSpoolModal.trayInfo}
      spoolmanEnabled={!!spoolmanEnabled}
    />{/if}

  {#if linkSpoolModal}<LinkSpoolModal
      isOpen={!!linkSpoolModal}
      onClose={() => (linkSpoolModal = null)}
      tagUid={linkSpoolModal.tagUid}
      trayUuid={linkSpoolModal.trayUuid}
      printerId={linkSpoolModal.printerId}
      amsId={linkSpoolModal.amsId}
      trayId={linkSpoolModal.trayId}
    />{/if}
</div>
