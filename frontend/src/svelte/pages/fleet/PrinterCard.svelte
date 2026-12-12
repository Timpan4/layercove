<script lang="ts">
  import { backdrop } from './dom';

  const fieldId = $props.id();

  import { queryKeys } from '../../../api/queryKeys';
  import { formatPrintName } from '../../../utils/printName';
  import { computePopoverPosition } from '../../../utils/popoverPosition';
  import {
    BED_TEMP_DEFAULTS,
    CHAMBER_TEMP_DEFAULTS,
    FAN_SPEED_DEFAULTS,
    NOZZLE_TEMP_DEFAULTS,
    buildPresetOptions,
  } from '../../../utils/temperatureFanPresets';
  import { isActivePrintState, normalizePrintState } from '../../../utils/printerState';
  import {
    Link,
    Unlink,
    Signal,
    Clock,
    MoreVertical,
    Trash2,
    RefreshCw,
    RotateCw,
    HardDrive,
    AlertTriangle,
    Terminal,
    Zap,
    Wrench,
    ChevronDown,
    Pencil,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Layers,
    Video,
    Loader2,
    Square,
    Pause,
    Play,
    X,
    Fan,
    Wind,
    AirVent,
    Download,
    ScanSearch,
    CheckCircle,
    CheckSquare,
    XCircle,
    User,
    Home,
    Printer as PrinterIcon,
    Info,
    Cable,
    Flame,
    Snowflake,
    Gauge,
    DoorOpen,
    DoorClosed,
    Move,
    LogIn,
    LogOut,
    Stethoscope,
    LineChart as LineChartIcon,
  } from '@lucide/svelte';
  import {
    api,
    firmwareApi,
    type Printer,
    type PrinterStatus,
    type AMSUnit,
    type LinkedSpoolInfo,
    type SpoolAssignment,
    type InventorySpool,
    type SmartPlug,
    type HeaterSensorKind,
  } from '../../../api/client';
  import { formatDateOnly, formatETA, formatDuration, parseUTCDate } from '../../../utils/date';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import FileManagerModal from './FileManagerModal.svelte';
  import MQTTDebugModal from './MQTTDebugModal.svelte';
  import HMSErrorModal from './HMSErrorModal.svelte';
  import { filterKnownHMSErrors } from './HMSErrorModalData';
  import PrinterQueueWidget from './PrinterQueueWidget.svelte';
  import AMSHistoryModal from './AMSHistoryModal.svelte';
  import AmsBackupModal from './AmsBackupModal.svelte';
  import HeaterHistoryModal from './HeaterHistoryModal.svelte';
  import FilamentHoverCard from './FilamentHoverCard.svelte';
  import EmptySlotHoverCard from './EmptySlotHoverCard.svelte';
  import LinkSpoolModal from '../inventory/LinkSpoolModal.svelte';
  import AssignSpoolModal from '../inventory/AssignSpoolModal.svelte';
  import ConfigureAmsSlotModal from '../inventory/ConfigureAmsSlotModal.svelte';
  import ChamberLight from './ChamberLight.svelte';
  import PlateClearedIcon from './PlateClearedIcon.svelte';
  import SkipObjectsModal from './SkipObjectsModal.svelte';
  import SkipObjectsIcon from './SkipObjectsIcon.svelte';
  import FileUploadModal from '../files/FileUploadModal.svelte';
  import PrinterInfoModal from './PrinterInfoModal.svelte';
  import {
    getAmsLabel,
    getGlobalTrayId,
    getFillBarColor,
    getSpoolmanFillLevel,
    computeInventoryFill,
    computeExtActive,
    getFallbackSpoolTag,
    isBambuLabSpool,
  } from '../../../utils/amsHelpers';
  import { getPrinterImage, getWifiStrength, filterCompatibleQueueItems } from '../../../utils/printer';
  import FilamentSlotCircle from './FilamentSlotCircle.svelte';
  import ConnectionDiagnosticModal from './ConnectionDiagnosticModal.svelte';
  import { getColorName } from '../../../utils/colors';
  import {
    DRYING_POPOVER_WIDTH,
    DRYING_POPOVER_ESTIMATED_HEIGHT,
    type SpoolmanSlotAssignmentRow,
    formatKValue,
    getEmptySlotKind,
    type PrinterMaintenanceInfo,
    type ViewMode,
    isPrintableArtifact,
    printableArtifactAccept,
    getStatusDisplay,
    MODELS_WITH_CHAMBER_FAN,
    mapModelCode,
    DRYING_PRESETS,
    isDryingModule,
    formatDryTime,
    maxDryingTemperature,
    clampDryingTemperature,
    dryingDefaults,
    isTrayLoadedInThisAms,
  } from './PrintersPageData';
  import NozzleBadge from './NozzleBadge.svelte';
  import NozzleSlotHoverCard from './NozzleSlotHoverCard.svelte';
  import DualNozzleHoverCard from './DualNozzleHoverCard.svelte';
  import NozzleRackCard from './NozzleRackCard.svelte';
  import NozzleIcon from './NozzleIcon.svelte';
  import HeaterThermometer from './HeaterThermometer.svelte';
  import AmsBackupBadge from './AmsBackupBadge.svelte';
  import HumidityIndicator from './HumidityIndicator.svelte';
  import TemperatureIndicator from './TemperatureIndicator.svelte';
  import CoverImage from './CoverImage.svelte';
  import ToolbarDropdown from './ToolbarDropdown.svelte';
  import IndicatorControlPopover from './IndicatorControlPopover.svelte';
  import NozzleTemperatureControlBox from './NozzleTemperatureControlBox.svelte';
  import AmsNameHoverCard from './AmsNameHoverCard.svelte';
  import FirmwareUpdateModal from './FirmwareUpdateModal.svelte';
  import EditPrinterModal from './EditPrinterModal.svelte';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { untrack, onDestroy } from 'svelte';
  import { inlineStyles, navigate } from './dom';

  let {
    printer,
    hideIfDisconnected,
    maintenanceInfo,
    viewMode = 'expanded',
    cardSize = 2,
    amsThresholds,
    spoolmanEnabled = false,
    linkedSpools,
    spoolmanUrl,
    spoolmanSyncMode,
    onGetAssignment,
    onUnassignSpool,
    spoolmanSpools,
    spoolmanSlotAssignments,
    spoolmanLoading = false,
    onUnassignSpoolmanSpool,
    timeFormat = 'system',
    cameraViewMode = 'window',
    onOpenEmbeddedCamera,
    checkPrinterFirmware = true,
    dryingPresets = DRYING_PRESETS,
    requirePlateClear = false,
    selectionMode = false,
    isSelected = false,
    onToggleSelect,
    onOpenCompactCard,
    nozzleTempPresets = NOZZLE_TEMP_DEFAULTS,
    bedTempPresets = BED_TEMP_DEFAULTS,
    chamberTempPresets = CHAMBER_TEMP_DEFAULTS,
    fanSpeedPresets = FAN_SPEED_DEFAULTS,
  }: {
    printer: Printer;
    hideIfDisconnected?: boolean;
    maintenanceInfo?: PrinterMaintenanceInfo;
    viewMode?: ViewMode;
    cardSize?: number;
    amsThresholds?: {
      humidityGood: number;
      humidityFair: number;
      tempGood: number;
      tempFair: number;
    };
    spoolmanEnabled?: boolean;
    hasUnlinkedSpools?: boolean;
    linkedSpools?: Record<string, LinkedSpoolInfo>;
    spoolmanUrl?: string | null;
    spoolmanSyncMode?: string | null;
    spoolAssignments?: SpoolAssignment[];
    onGetAssignment?: (printerId: number, amsId: number, trayId: number) => SpoolAssignment | undefined;
    onUnassignSpool?: (printerId: number, amsId: number, trayId: number) => void;
    spoolmanSpools?: InventorySpool[];
    spoolmanSlotAssignments?: SpoolmanSlotAssignmentRow[];
    spoolmanLoading?: boolean;
    onUnassignSpoolmanSpool?: (spoolmanSpoolId: number) => void;
    timeFormat?: 'system' | '12h' | '24h';
    cameraViewMode?: 'window' | 'embedded';
    onOpenEmbeddedCamera?: (printerId: number, printerName: string) => void;
    checkPrinterFirmware?: boolean;
    dryingPresets?: typeof DRYING_PRESETS;
    requirePlateClear?: boolean;
    selectionMode?: boolean;
    isSelected?: boolean;
    onToggleSelect?: (id: number) => void;
    onOpenCompactCard?: (id: number) => void;
    nozzleTempPresets?: readonly [number, number, number];
    bedTempPresets?: readonly [number, number, number];
    chamberTempPresets?: readonly [number, number, number];
    fanSpeedPresets?: readonly [number, number, number];
  } = $props();
  const isBambu = $derived(printer.provider !== 'moonraker');
  const capabilities = $derived(
    printer.capabilities ?? {
      upload_gcode: true,
      upload_3mf: true,
      start_print: true,
      pause: true,
      resume: true,
      cancel: true,
      emergency_stop: false,
      camera: true,
      bed_temperature: true,
      extruder_temperature: true,
      chamber_temperature: true,
      ams: true,
      plate_selection: true,
      speed_control: true,
      firmware_information: true,
      object_cancellation: true,
    },
  );
  const unsupportedArtifactMessage = $derived(
    capabilities.upload_gcode
      ? capabilities.upload_3mf
        ? $t('printers.dropNotPrintable', 'Only .gcode and .gcode.3mf files can be printed')
        : $t('printers.dropNotPrintableGcode', 'Only .gcode files can be printed on this printer')
      : $t('printers.dropNotPrintable3mf', 'Only .gcode.3mf files can be printed on this printer'),
  );
  let showMenu = $state.raw(false);
  let showDeleteConfirm = $state.raw(false);
  let deleteArchives = $state.raw(true);
  let showEditModal = $state.raw(false);
  let showFileManager = $state.raw(false);
  let showMQTTDebug = $state.raw(false);
  let showPowerOnConfirm = $state.raw(false);
  let showPowerOffConfirm = $state.raw(false);
  let haToggleConfirm = $state.raw<SmartPlug | null>(null);
  let showHMSModal = $state.raw(false);
  let amsBackupModalOpen = $state.raw(false);
  let showStopConfirm = $state.raw(false);
  let showEmergencyStopConfirm = $state.raw(false);
  let showPauseConfirm = $state.raw(false);
  let showSpeedMenu = $state.raw<number | null>(null);
  let showAirductMenu = $state.raw<number | null>(null);
  let showBedJogMenu = $state.raw<number | null>(null);
  let statusControlMenu = $state.raw<string | null>(null);
  let bedJogStep = $state.raw<number>(10);
  let showNotHomedModal = $state.raw<null | {
    distance: number;
  }>(null);
  let showResumeConfirm = $state.raw(false);
  let showSkipObjectsModal = $state.raw(false);
  let showUploadForPrint = $state.raw(false);
  let showPrinterInfo = $state.raw(false);
  let showDiagnostic = $state.raw(false);
  const closePrinterInfo = () => (showPrinterInfo = false);
  let printAfterUpload = $state.raw<{
    id: number;
    filename: string;
  } | null>(null);
  let dryingPopoverAmsId = $state.raw<number | null>(null);
  let dryingPopoverModuleType = $state.raw<string>('n3f');
  let dryingFilament = $state.raw('PLA');
  let dryingTemp = $state.raw(50);
  let dryingDuration = $state.raw(4);
  let dryingRotateTray = $state.raw(false);
  let dryingPopoverPos = $state.raw<{
    top: number;
    left: number;
  } | null>(null);
  function openDrying(ams: AMSUnit, trigger: HTMLElement) {
    const firstTray = ams.tray.find(tray => tray.tray_type);
    dryingFilament = (firstTray?.tray_type || 'PLA').split(' ')[0].toUpperCase();
    const defaults = dryingDefaults(ams.module_type, dryingFilament, dryingPresets);
    dryingTemp = defaults.temp;
    dryingDuration = defaults.duration;
    dryingRotateTray = defaults.rotateTray;
    dryingPopoverModuleType = ams.module_type;
    dryingPopoverAmsId = ams.id;
    dryingPopoverPos = computePopoverPosition({
      triggerRect: trigger.getBoundingClientRect(),
      popoverWidth: DRYING_POPOVER_WIDTH,
      estimatedHeight: DRYING_POPOVER_ESTIMATED_HEIGHT,
      horizontalAlign: 'center',
    });
  }
  let isDraggingFile = $state.raw(false);
  let isDropUploading = $state.raw(false);
  const printerActionsMenuRef: { current: HTMLDivElement | null } = { current: null };
  const dragCounterRef = { current: 0 };
  let amsHistoryModal = $state.raw<{
    amsId: number;
    amsLabel: string;
    mode: 'humidity' | 'temperature';
  } | null>(null);
  let heaterHistoryModal = $state.raw<{
    initialKind: HeaterSensorKind;
    availableKinds: HeaterSensorKind[];
  } | null>(null);
  let linkSpoolModal = $state.raw<{
    tagUid: string;
    trayUuid: string;
    printerId: number;
    amsId: number;
    trayId: number;
  } | null>(null);
  let assignSpoolModal = $state.raw<{
    printerId: number;
    amsId: number;
    trayId: number;
    trayInfo: {
      type: string;
      color: string;
      location: string;
      material?: string;
      profile?: string;
    };
  } | null>(null);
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
  let showFirmwareModal = $state.raw(false);
  let plateCheckResult = $state.raw<{
    is_empty: boolean;
    confidence: number;
    difference_percent: number;
    message: string;
    debug_image_url?: string;
    needs_calibration: boolean;
    light_warning?: boolean;
    reference_count?: number;
    max_references?: number;
    roi?: {
      x: number;
      y: number;
      w: number;
      h: number;
    };
  } | null>(null);
  let isCheckingPlate = $state.raw(false);
  let isCalibrating = $state.raw(false);
  let editingRoi = $state.raw<{
    x: number;
    y: number;
    w: number;
    h: number;
  } | null>(null);
  let isSavingRoi = $state.raw(false);
  let plateCheckLightWasOff = $state.raw(false);
  const statusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(printer.id),
    queryFn: () => api.getPrinterStatus(printer.id),
    refetchInterval: 30000,
  }));
  const { data: status } = $derived(statusQuery.current);
  const printState = $derived(normalizePrintState(status?.state));
  const firmwareInfoQuery = createQuery(() => ({
    queryKey: ['firmwareUpdate', printer.id],
    queryFn: () => firmwareApi.checkPrinterUpdate(printer.id),
    staleTime: 5 * 60 * 1000,
    refetchInterval: 5 * 60 * 1000,
    enabled:
      isBambu && capabilities.firmware_information && checkPrinterFirmware && hasPermission('firmware:read'),
  }));
  const { data: firmwareInfo } = $derived(firmwareInfoQuery.current);
  const trayInfoIds = $derived.by(() => {
    const ids = new Set<string>();
    if (status?.ams) {
      for (const ams of status.ams) {
        for (const tray of ams.tray || []) {
          if (tray.tray_info_idx) {
            ids.add(tray.tray_info_idx);
          }
        }
      }
    }
    for (const vt of status?.vt_tray ?? []) {
      if (vt.tray_info_idx) ids.add(vt.tray_info_idx);
    }
    if (status?.nozzle_rack) {
      for (const slot of status.nozzle_rack) {
        if (slot.filament_id) {
          ids.add(slot.filament_id);
        }
      }
    }
    return Array.from(ids);
  });
  const loadedFilamentTypes = $derived.by(() => {
    const types = new Set<string>();
    if (status?.ams) {
      for (const ams of status.ams) {
        for (const tray of ams.tray || []) {
          if (tray.tray_type) types.add(tray.tray_type.toUpperCase());
        }
      }
    }
    for (const vt of status?.vt_tray ?? []) {
      if (vt.tray_type) types.add(vt.tray_type.toUpperCase());
    }
    return types;
  });
  const loadedFilaments = $derived.by(() => {
    const filaments = new Set<string>();
    if (status?.ams) {
      for (const ams of status.ams) {
        for (const tray of ams.tray || []) {
          if (tray.tray_type && tray.tray_color) {
            const color = tray.tray_color.replace('#', '').toLowerCase().slice(0, 6);
            filaments.add(`${tray.tray_type.toUpperCase()}:${color}`);
          }
        }
      }
    }
    for (const vt of status?.vt_tray ?? []) {
      if (vt.tray_type && vt.tray_color) {
        const color = vt.tray_color.replace('#', '').toLowerCase().slice(0, 6);
        filaments.add(`${vt.tray_type.toUpperCase()}:${color}`);
      }
    }
    return filaments;
  });
  const filamentInfoQuery = createQuery(() => ({
    queryKey: ['filamentInfo', trayInfoIds],
    queryFn: () => api.getFilamentInfo(trayInfoIds),
    enabled: isBambu && capabilities.ams && trayInfoIds.length > 0,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: filamentInfo } = $derived(filamentInfoQuery.current);
  const slotPresetsQuery = createQuery(() => ({
    queryKey: ['slotPresets', printer.id],
    queryFn: () => api.getSlotPresets(printer.id),
    staleTime: 2 * 60 * 1000,
    enabled: isBambu && capabilities.ams,
  }));
  const { data: slotPresets } = $derived(slotPresetsQuery.current);
  const activeArchiveId = $derived(
    isActivePrintState(status?.state) ? (status?.current_archive_id ?? null) : null,
  );
  const activeArchivePlatesQuery = createQuery(() => ({
    queryKey: ['archive-plates', activeArchiveId],
    queryFn: () => api.getArchivePlates(activeArchiveId!),
    enabled: isBambu && capabilities.plate_selection && activeArchiveId != null,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: activeArchivePlates } = $derived(activeArchivePlatesQuery.current);
  const activePlateLabel = $derived(
    (() => {
      if (!activeArchivePlates?.is_multi_plate || status?.current_plate_id == null) return null;
      const plate = activeArchivePlates.plates.find((p) => p.index === status.current_plate_id);
      return (
        plate?.name ||
        $t('printers.plateNumber', 'Plate {{number}}', {
          number: status.current_plate_id,
        })
      );
    })(),
  );
  const amsLabelsQuery = createQuery(() => ({
    queryKey: ['amsLabels', printer.id],
    queryFn: () => api.getAmsLabels(printer.id),
    staleTime: 5 * 60 * 1000,
    enabled: isBambu && capabilities.ams,
  }));
  const { data: amsLabels, refetch: refetchAmsLabels } = $derived(amsLabelsQuery.current);
  let cachedWifiSignal = $state.raw<number | null>(null);
  $effect(() => {
    void [status?.wifi_signal];
    return untrack(() => {
      if (status?.wifi_signal != null) {
        cachedWifiSignal = status.wifi_signal;
      }
    });
  });
  const wifiSignal = $derived(status?.wifi_signal ?? cachedWifiSignal);
  const cachedConnected: { current: boolean | undefined } = { current: undefined };
  $effect(() => {
    void [status?.connected];
    return untrack(() => {
      if (status?.connected !== undefined) {
        cachedConnected.current = status.connected;
      }
    });
  });
  const isConnected = $derived(status?.connected ?? cachedConnected.current);
  const cachedAmsExtruderMap: { current: Record<string, number> } = { current: {} };
  $effect(() => {
    void [status?.ams_extruder_map];
    return untrack(() => {
      if (status?.ams_extruder_map && Object.keys(status.ams_extruder_map).length > 0) {
        cachedAmsExtruderMap.current = status.ams_extruder_map;
      }
    });
  });
  const amsExtruderMap = $derived(
    status?.ams_extruder_map && Object.keys(status.ams_extruder_map).length > 0
      ? status.ams_extruder_map
      : cachedAmsExtruderMap.current,
  );
  const cachedAmsData: { current: AMSUnit[] } = { current: [] };
  $effect(() => {
    void [status?.ams];
    return untrack(() => {
      if (status?.ams && status.ams.length > 0) {
        cachedAmsData.current = status.ams;
      }
    });
  });
  const amsData = $derived(status?.ams && status.ams.length > 0 ? status.ams : cachedAmsData.current);
  const cachedTrayNow: { current: number | undefined } = { current: undefined };
  const currentTrayNow = $derived(status?.tray_now);
  $effect(() => {
    if (currentTrayNow !== undefined && currentTrayNow !== 255) {
      cachedTrayNow.current = currentTrayNow;
    } else if (currentTrayNow === 255) {
      cachedTrayNow.current = undefined;
    }
  });
  const effectiveTrayNow = $derived(
    currentTrayNow !== undefined && currentTrayNow !== 255 ? currentTrayNow : cachedTrayNow.current,
  );
  const smartPlugQuery = createQuery(() => ({
    queryKey: ['smartPlugByPrinter', printer.id],
    queryFn: () => api.getSmartPlugByPrinter(printer.id),
  }));
  const { data: smartPlug } = $derived(smartPlugQuery.current);
  const scriptPlugsQuery = createQuery(() => ({
    queryKey: ['scriptPlugsByPrinter', printer.id],
    queryFn: () => api.getScriptPlugsByPrinter(printer.id),
  }));
  const { data: scriptPlugs } = $derived(scriptPlugsQuery.current);
  const plugStatusQuery = createQuery(() => ({
    queryKey: ['smartPlugStatus', smartPlug?.id],
    queryFn: () => (smartPlug ? api.getSmartPlugStatus(smartPlug.id) : null),
    enabled: !!smartPlug,
    refetchInterval: 10000,
  }));
  const { data: plugStatus } = $derived(plugStatusQuery.current);
  const queueItemsQuery = createQuery(() => ({
    queryKey: ['queue', printer.id, 'pending'],
    queryFn: () => api.getQueue(printer.id, 'pending'),
  }));
  const { data: queueItems } = $derived(queueItemsQuery.current);
  const queueCount = $derived.by(() => {
    if (!queueItems?.length) return 0;
    return filterCompatibleQueueItems(queueItems, loadedFilamentTypes, loadedFilaments).length;
  });
  const printingQueueItemsQuery = createQuery(() => ({
    queryKey: ['queue', printer.id, 'printing'],
    queryFn: () => api.getQueue(printer.id, 'printing'),
    enabled: isActivePrintState(status?.state),
  }));
  const { data: printingQueueItems } = $derived(printingQueueItemsQuery.current);
  const reprintUserQuery = createQuery(() => ({
    queryKey: ['currentPrintUser', printer.id],
    queryFn: () => api.getCurrentPrintUser(printer.id),
    enabled: isActivePrintState(status?.state),
  }));
  const { data: reprintUser } = $derived(reprintUserQuery.current);
  const currentPrintUser = $derived(
    printingQueueItems?.[0]?.created_by_username ||
      printingQueueItems?.[0]?.started_by_username ||
      reprintUser?.username,
  );
  const lastPrintsQuery = createQuery(() => ({
    queryKey: ['archives', printer.id, 'last'],
    queryFn: () => api.getArchives(printer.id, 1, 0),
    enabled: status?.connected && !isActivePrintState(status?.state),
  }));
  const { data: lastPrints } = $derived(lastPrintsQuery.current);
  const lastPrint = $derived(lastPrints?.[0]);
  const isPrintingOrPaused = $derived(isActivePrintState(status?.state));
  const needsPlateClear = $derived(requirePlateClear && status?.awaiting_plate_clear === true);
  const showClearPlateButton = $derived(status?.connected && needsPlateClear && !isPrintingOrPaused);
  const activePrintName = $derived(
    status?.current_print && isPrintingOrPaused
      ? formatPrintName(
          status.subtask_name || status.current_print || null,
          status.gcode_file,
          $t,
          activePlateLabel,
        )
      : null,
  );
  let retainedPrintJob = $state.raw<{
    name: string;
    coverUrl: string | null;
  } | null>(null);
  $effect(() => {
    void [activePrintName, needsPlateClear, status?.cover_url];
    return untrack(() => {
      if (activePrintName) {
        retainedPrintJob = {
          name: activePrintName,
          coverUrl: status?.cover_url ?? null,
        };
      } else if (!needsPlateClear) {
        retainedPrintJob = null;
      }
    });
  });
  const plateStatus = $derived(
    (() => {
      if (!requirePlateClear || !status?.connected) return null;
      if (isPrintingOrPaused) {
        return {
          label: $t('printers.plateStatus.inUse'),
          className: 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400',
        };
      }
      if (status.awaiting_plate_clear) {
        return {
          label: $t('printers.plateStatus.notCleared'),
          className: 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400',
        };
      }
      return {
        label: $t('printers.plateStatus.cleared'),
        className: 'bg-status-ok/20 text-status-ok',
      };
    })(),
  );
  const shouldHide = $derived(hideIfDisconnected && isConnected === false);
  const deleteMutation = createMutation({
    mutationFn: (options: { deleteArchives: boolean }) =>
      api.deletePrinter(printer.id, options.deleteArchives),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['printers'],
      });
      queryClient.invalidateQueries({
        queryKey: ['archives'],
      });
      queryClient.invalidateQueries({
        queryKey: ['maintenanceOverview'],
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToDelete'), 'error'),
  });
  const connectMutation = createMutation({
    mutationFn: () => api.connectPrinter(printer.id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
  });
  const forceRefreshMutation = createMutation({
    mutationFn: () => api.refreshPrinterStatus(printer.id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      showToast($t('printers.forceRefreshSuccess'), 'success');
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const unlinkSpoolMutation = createMutation({
    mutationFn: (spoolId: number) => api.unlinkSpool(spoolId),
    onSuccess: (result) => {
      showToast($t('spoolman.unlinkSuccess') || result?.message, 'success');
      queryClient.invalidateQueries({
        queryKey: ['linked-spools'],
      });
      queryClient.invalidateQueries({
        queryKey: ['unlinked-spools'],
      });
      queryClient.invalidateQueries({
        queryKey: ['spoolman-slot-assignments'],
      });
    },
    onError: (error: Error) => {
      showToast(error.message || $t('spoolman.unlinkFailed'), 'error');
    },
  });
  const startDryingMutation = createMutation({
    mutationFn: ({
      amsId,
      temp,
      duration,
      filament,
      rotateTray,
    }: {
      amsId: number;
      temp: number;
      duration: number;
      filament: string;
      rotateTray: boolean;
    }) => api.startDrying(printer.id, amsId, temp, duration, filament, rotateTray),
    onSuccess: () => {
      dryingPopoverAmsId = null;
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const stopDryingMutation = createMutation({
    mutationFn: (amsId: number) => api.stopDrying(printer.id, amsId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const setAmsBackupMutation = createMutation({
    mutationFn: (enabled: boolean) => api.setAmsFilamentBackup(printer.id, enabled),
    onSuccess: (_data, enabled) => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      showToast(
        $t(enabled ? 'printers.amsBackup.toastEnabled' : 'printers.amsBackup.toastDisabled'),
        'success',
      );
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const powerControlMutation = createMutation({
    mutationFn: (action: 'on' | 'off') =>
      smartPlug ? api.controlSmartPlug(smartPlug.id, action) : Promise.reject('No plug'),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['smartPlugStatus', smartPlug?.id],
      });
    },
  });
  const toggleAutoOffMutation = createMutation({
    mutationFn: (enabled: boolean) =>
      smartPlug
        ? api.updateSmartPlug(smartPlug.id, {
            auto_off: enabled,
          })
        : Promise.reject('No plug'),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['smartPlugByPrinter', printer.id],
      });
      queryClient.invalidateQueries({
        queryKey: ['smart-plugs'],
      });
    },
  });
  const runScriptMutation = createMutation({
    mutationFn: ({ id, action }: { id: number; action: 'on' | 'toggle' }) => api.controlSmartPlug(id, action),
    onSuccess: () => {
      showToast($t('printers.toast.scriptTriggered'));
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToRunScript'), 'error'),
  });
  const stopPrintMutation = createMutation({
    mutationFn: () => api.stopPrint(printer.id),
    onSuccess: () => {
      showToast($t('printers.toast.printStopped'));
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToStopPrint'), 'error'),
  });
  const pausePrintMutation = createMutation({
    mutationFn: () => api.pausePrint(printer.id),
    onSuccess: () => {
      showToast($t('printers.toast.printPaused'));
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToPausePrint'), 'error'),
  });
  const resumePrintMutation = createMutation({
    mutationFn: () => api.resumePrint(printer.id),
    onSuccess: () => {
      showToast($t('printers.toast.printResumed'));
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToResumePrint'), 'error'),
  });
  const emergencyStopMutation = createMutation({
    mutationFn: () => api.emergencyStop(printer.id),
    onSuccess: () => {
      showToast($t('printers.emergencyStopSent'), 'success');
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.emergencyStopFailed'), 'error'),
  });
  const clearPlateMutation = createMutation({
    mutationFn: () => api.clearPlate(printer.id),
    onSuccess: () => {
      showToast($t('queue.clearPlateSuccess'));
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: PrinterStatus | undefined) =>
        old
          ? {
              ...old,
              awaiting_plate_clear: false,
            }
          : old,
      );
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      queryClient.invalidateQueries({
        queryKey: ['queue', printer.id],
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const nozzleTemperatureMutation = createMutation({
    mutationFn: ({ target, nozzle }: { target: number; nozzle: number }) =>
      api.setNozzleTemperature(printer.id, target, nozzle),
    onSuccess: (result) => {
      statusControlMenu = null;
      showToast(result.message);
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const bedTemperatureMutation = createMutation({
    mutationFn: (target: number) => api.setBedTemperature(printer.id, target),
    onSuccess: (result) => {
      statusControlMenu = null;
      showToast(result.message);
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const chamberTemperatureMutation = createMutation({
    mutationFn: (target: number) => api.setChamberTemperature(printer.id, target),
    onSuccess: (result) => {
      statusControlMenu = null;
      showToast(result.message);
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const fanSpeedMutation = createMutation({
    mutationFn: ({ fan, speed }: { fan: 'part' | 'aux' | 'chamber'; speed: number }) =>
      api.setFanSpeed(printer.id, fan, speed),
    onMutate: async ({ fan, speed }) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printer.id));
      const fanField = {
        part: 'cooling_fan_speed',
        aux: 'big_fan1_speed',
        chamber: 'big_fan2_speed',
      }[fan];
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: PrinterStatus | undefined) =>
        old
          ? {
              ...old,
              [fanField]: speed,
            }
          : old,
      );
      return {
        previousStatus,
      };
    },
    onSuccess: (result) => {
      statusControlMenu = null;
      showToast(result.message);
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error, _variables, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(printer.id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error');
    },
  });
  const selectExtruderMutation = createMutation({
    mutationFn: (extruder: number) => api.selectExtruder(printer.id, extruder),
    onMutate: async (extruder) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printer.id));
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: PrinterStatus | undefined) =>
        old
          ? {
              ...old,
              active_extruder: extruder,
            }
          : old,
      );
      return {
        previousStatus,
      };
    },
    onSuccess: (result) => {
      statusControlMenu = null;
      showToast(result.message);
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
    },
    onError: (error: Error, _extruder, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(printer.id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error');
    },
  });
  const chamberLightMutation = createMutation({
    mutationFn: (on: boolean) => api.setChamberLight(printer.id, on),
    onMutate: async (on) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printer.id));
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: typeof status) => ({
        ...old,
        chamber_light: on,
      }));
      return {
        previousStatus,
      };
    },
    onSuccess: (_, on) => {
      showToast(`Chamber light ${on ? 'on' : 'off'}`);
    },
    onError: (error: Error, _, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(printer.id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToControlChamberLight'), 'error');
    },
  });
  const printSpeedMutation = createMutation({
    mutationFn: (mode: number) => api.setPrintSpeed(printer.id, mode),
    onMutate: async (mode) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printer.id));
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: typeof status) => ({
        ...old,
        speed_level: mode,
      }));
      return {
        previousStatus,
      };
    },
    onError: (error: Error, _, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(printer.id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToSetSpeed'), 'error');
    },
  });
  const airductMutation = createMutation({
    mutationFn: (mode: 'cooling' | 'heating') => api.setAirductMode(printer.id, mode),
    onMutate: async (mode) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printer.id));
      queryClient.setQueryData(queryKeys.printerStatus(printer.id), (old: typeof status) => ({
        ...old,
        airduct_mode: mode === 'cooling' ? 0 : 1,
      }));
      return {
        previousStatus,
      };
    },
    onError: (error: Error, _, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(printer.id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error');
    },
  });
  const bedJogMutation = createMutation({
    mutationFn: ({ distance, force }: { distance: number; force?: boolean }) =>
      api.bedJog(printer.id, distance, force ?? false),
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const xyJogMutation = createMutation({
    mutationFn: ({ x, y }: { x: number; y: number }) => api.xyJog(printer.id, x, y),
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const extruderJogMutation = createMutation({
    mutationFn: (distance: number) => api.extruderJog(printer.id, distance),
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const homeAxesMutation = createMutation({
    mutationFn: (axes: 'z' | 'xy' | 'all') => api.homeAxes(printer.id, axes),
    onSuccess: () => {
      try {
        sessionStorage.setItem(`bambuddy.bedJog.warned.${printer.id}`, '1');
      } catch {}
      showToast($t('printers.bedJog.homingStarted'));
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSendCommand'), 'error'),
  });
  const plateDetectionMutation = createMutation({
    mutationFn: (enabled: boolean) =>
      api.updatePrinter(printer.id, {
        plate_detection_enabled: enabled,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: ['printers'],
      });
      showToast(
        plateDetectionMutation.variables
          ? $t('printers.toast.plateCheckEnabled')
          : $t('printers.toast.plateCheckDisabled'),
      );
    },
    onError: (error: Error) =>
      showToast(error.message || $t('printers.toast.failedToUpdateSetting'), 'error'),
  });
  const maintenanceMutation = createMutation({
    mutationFn: (isActive: boolean) =>
      api.updatePrinter(printer.id, {
        is_active: isActive,
      }),
    onSuccess: (_data, isActive) => {
      queryClient.invalidateQueries({
        queryKey: ['printers'],
      });
      queryClient.invalidateQueries({
        queryKey: queryKeys.printerStatus(printer.id),
      });
      showToast(
        isActive
          ? $t('printers.maintenance.toastExited', {
              name: printer.name,
            })
          : $t('printers.maintenance.toastEntered', {
              name: printer.name,
            }),
        'success',
      );
    },
    onError: (error: Error) =>
      showToast(error.message || $t('printers.toast.failedToUpdateSetting'), 'error'),
  });
  let confirmMaintenanceEnter = $state.raw(false);
  const handleEnterMaintenance = () => {
    if (isActivePrintState(status?.state)) {
      confirmMaintenanceEnter = true;
    } else {
      maintenanceMutation.mutate(false);
    }
  };
  const isPrintingWithObjects = $derived(
    isActivePrintState(status?.state) && (status?.printable_objects_count ?? 0) >= 2,
  );
  const objectsDataQuery = createQuery(() => ({
    queryKey: ['printableObjects', printer.id],
    queryFn: () => api.getPrintableObjects(printer.id),
    enabled: isBambu && capabilities.object_cancellation && (showSkipObjectsModal || isPrintingWithObjects),
    refetchInterval:
      isBambu && capabilities.object_cancellation
        ? showSkipObjectsModal
          ? 5000
          : isPrintingWithObjects
            ? 30000
            : false
        : false,
  }));
  const { data: objectsData } = $derived(objectsDataQuery.current);
  let refreshingSlot = $state.raw<{
    amsId: number;
    slotId: number;
  } | null>(null);
  const seenBusyStateRef: { current: boolean } = { current: false };
  const refreshTimeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  let minimumRefreshTimer: number | undefined;
  onDestroy(() => {
    clearTimeout(minimumRefreshTimer);
    if (refreshTimeoutRef.current) clearTimeout(refreshTimeoutRef.current);
    if (deferredClearRef.current) clearTimeout(deferredClearRef.current);
  });
  const minTimePassedRef: { current: boolean } = { current: false };
  const refreshAmsSlotMutation = createMutation({
    mutationFn: ({ amsId, slotId }: { amsId: number; slotId: number }) =>
      api.refreshAmsSlot(printer.id, amsId, slotId),
    onMutate: ({ amsId, slotId }) => {
      if (refreshTimeoutRef.current) {
        clearTimeout(refreshTimeoutRef.current);
      }
      seenBusyStateRef.current = false;
      minTimePassedRef.current = false;
      refreshingSlot = {
        amsId,
        slotId,
      };
      clearTimeout(minimumRefreshTimer);
      minimumRefreshTimer = window.setTimeout(() => {
        minTimePassedRef.current = true;
      }, 2000);
      refreshTimeoutRef.current = setTimeout(() => {
        refreshingSlot = null;
      }, 30000);
    },
    onSuccess: (data) => {
      showToast(data.message || $t('printers.toast.rfidRereadInitiated'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('printers.toast.failedToRereadRfid'), 'error');
      if (refreshTimeoutRef.current) {
        clearTimeout(refreshTimeoutRef.current);
      }
      refreshingSlot = null;
    },
  });
  const loadAmsTrayMutation = createMutation({
    mutationFn: ({ trayId }: { trayId: number }) => api.loadAmsTray(printer.id, trayId),
    onSuccess: (data) => {
      showToast(data.message || $t('printers.toast.loadInitiated'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('printers.toast.failedToLoad'), 'error');
    },
  });
  const unloadAmsMutation = createMutation({
    mutationFn: () => api.unloadAms(printer.id),
    onSuccess: (data) => {
      showToast(data.message || $t('printers.toast.unloadInitiated'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('printers.toast.failedToUnload'), 'error');
    },
  });
  let plateReferences = $state.raw<{
    references: Array<{
      index: number;
      label: string;
      timestamp: string;
      has_image: boolean;
      thumbnail_url: string;
    }>;
    max_references: number;
  } | null>(null);
  let editingRefLabel = $state.raw<{
    index: number;
    label: string;
  } | null>(null);
  const fetchPlateReferences = async () => {
    try {
      const data = await api.getPlateReferences(printer.id);
      plateReferences = data;
    } catch {}
  };
  const handleTogglePlateDetection = () => {
    plateDetectionMutation.mutate(!printer.plate_detection_enabled);
  };
  const handleOpenPlateManagement = async () => {
    isCheckingPlate = true;
    plateCheckResult = null;
    const lightWasOff = status?.chamber_light === false;
    plateCheckLightWasOff = lightWasOff;
    if (lightWasOff) {
      await api.setChamberLight(printer.id, true);
      await new Promise((resolve) => setTimeout(resolve, 2500));
    }
    try {
      const result = await api.checkPlateEmpty(printer.id, {
        includeDebugImage: true,
      });
      plateCheckResult = result;
      fetchPlateReferences();
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('printers.toast.failedToCheckPlate'), 'error');
      if (lightWasOff) {
        await api.setChamberLight(printer.id, false);
        plateCheckLightWasOff = false;
      }
    } finally {
      isCheckingPlate = false;
    }
  };
  const closePlateCheckModal = async () => {
    plateCheckResult = null;
    if (plateCheckLightWasOff) {
      await api.setChamberLight(printer.id, false);
      plateCheckLightWasOff = false;
    }
  };
  const handleCalibratePlate = async (label?: string) => {
    isCalibrating = true;
    try {
      const result = await api.calibratePlateDetection(printer.id, {
        label,
      });
      if (result.success) {
        showToast(result.message || $t('printers.toast.calibrationSaved'), 'success');
        fetchPlateReferences();
        const checkResult = await api.checkPlateEmpty(printer.id, {
          includeDebugImage: true,
        });
        plateCheckResult = checkResult;
      } else {
        showToast(result.message || $t('printers.toast.calibrationFailed'), 'error');
      }
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('printers.toast.calibrationFailed'), 'error');
    } finally {
      isCalibrating = false;
    }
  };
  const handleUpdateRefLabel = async (index: number, label: string) => {
    try {
      await api.updatePlateReferenceLabel(printer.id, index, label);
      editingRefLabel = null;
      fetchPlateReferences();
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('printers.toast.failedToUpdateLabel'), 'error');
    }
  };
  const handleDeleteRef = async (index: number) => {
    try {
      await api.deletePlateReference(printer.id, index);
      showToast($t('printers.toast.referenceDeleted'), 'success');
      fetchPlateReferences();
      const checkResult = await api.checkPlateEmpty(printer.id, {
        includeDebugImage: true,
      });
      plateCheckResult = checkResult;
    } catch (error) {
      showToast(
        error instanceof Error ? error.message : $t('printers.toast.failedToDeleteReference'),
        'error',
      );
    }
  };
  const handleSaveRoi = async () => {
    if (!editingRoi) return;
    isSavingRoi = true;
    try {
      await api.updatePrinter(printer.id, {
        plate_detection_roi: editingRoi,
      });
      showToast($t('printers.toast.detectionAreaSaved'), 'success');
      editingRoi = null;
      const checkResult = await api.checkPlateEmpty(printer.id, {
        includeDebugImage: true,
      });
      plateCheckResult = checkResult;
    } catch (error) {
      showToast(
        error instanceof Error ? error.message : $t('printers.toast.failedToSaveDetectionArea'),
        'error',
      );
    } finally {
      isSavingRoi = false;
    }
  };
  $effect(() => {
    void [plateCheckResult, closePlateCheckModal];
    return untrack(() => {
      const handleEscape = (e: KeyboardEvent) => {
        if (e.key === 'Escape' && plateCheckResult) {
          closePlateCheckModal();
        }
      };
      window.addEventListener('keydown', handleEscape);
      return () => window.removeEventListener('keydown', handleEscape);
    });
  });
  const deferredClearRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  $effect(() => {
    void [status?.ams_status_main, refreshingSlot];
    return untrack(() => {
      if (!refreshingSlot) return;
      const amsStatus = status?.ams_status_main ?? 0;
      if (amsStatus !== 0) {
        seenBusyStateRef.current = true;
        if (deferredClearRef.current) {
          clearTimeout(deferredClearRef.current);
          deferredClearRef.current = null;
        }
      }
      if (seenBusyStateRef.current && amsStatus === 0) {
        if (minTimePassedRef.current) {
          if (refreshTimeoutRef.current) {
            clearTimeout(refreshTimeoutRef.current);
          }
          refreshingSlot = null;
        } else {
          if (!deferredClearRef.current) {
            deferredClearRef.current = setTimeout(() => {
              if (refreshTimeoutRef.current) {
                clearTimeout(refreshTimeoutRef.current);
              }
              refreshingSlot = null;
            }, 2000);
          }
        }
      }
      return () => {
        if (deferredClearRef.current) {
          clearTimeout(deferredClearRef.current);
        }
      };
    });
  });
  $effect(() => {
    void [showMenu];
    return untrack(() => {
      if (!showMenu) return;
      const handleClickOutside = (event: MouseEvent) => {
        const target = event.target as Node;
        if (!printerActionsMenuRef.current?.contains(target)) {
          showMenu = false;
        }
      };
      document.addEventListener('mousedown', handleClickOutside);
      return () => document.removeEventListener('mousedown', handleClickOutside);
    });
  });
  const getImageSize = () => {
    switch (cardSize) {
      case 1:
        return 'w-10 h-10';
      case 2:
        return 'w-14 h-14';
      case 3:
        return 'w-16 h-16';
      case 4:
        return 'w-20 h-20';
      default:
        return 'w-14 h-14';
    }
  };
  const getTitleSize = () => {
    switch (cardSize) {
      case 1:
        return 'text-base truncate';
      case 2:
        return 'text-lg';
      case 3:
        return 'text-xl';
      case 4:
        return 'text-2xl';
      default:
        return 'text-lg';
    }
  };
  const getSpacing = () => {
    switch (cardSize) {
      case 1:
        return 'mb-2';
      case 2:
        return 'mb-4';
      case 3:
        return 'mb-5';
      case 4:
        return 'mb-6';
      default:
        return 'mb-4';
    }
  };
  const canStartPrint = $derived(
    capabilities.start_print && (capabilities.upload_gcode || capabilities.upload_3mf),
  );
  const canDrop = $derived(
    isConnected && !isActivePrintState(status?.state) && canStartPrint && hasPermission('printers:control'),
  );
  const handleCardDragEnter = (e: DragEvent) => {
    e.preventDefault();
    dragCounterRef.current++;
    if (dragCounterRef.current === 1) isDraggingFile = true;
  };
  const handleCardDragOver = (e: DragEvent) => {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = canDrop ? 'copy' : 'none';
  };
  const handleCardDragLeave = (e: DragEvent) => {
    e.preventDefault();
    dragCounterRef.current--;
    if (dragCounterRef.current === 0) isDraggingFile = false;
  };
  const handleCardDrop = async (e: DragEvent) => {
    e.preventDefault();
    dragCounterRef.current = 0;
    isDraggingFile = false;
    if (!canDrop) return;
    const droppedFiles = Array.from(e.dataTransfer?.files ?? []);
    const file = droppedFiles[0];
    if (!file) return;
    if (!isPrintableArtifact(file.name, capabilities)) {
      showToast(unsupportedArtifactMessage, 'error');
      return;
    }
    isDropUploading = true;
    try {
      const result = await api.uploadLibraryFile(file, null);
      const slicedFor = (result.metadata as Record<string, unknown>)?.sliced_for_model as string | undefined;
      const printerModel = mapModelCode(printer.model);
      if (slicedFor && printerModel && slicedFor.toLowerCase() !== printerModel.toLowerCase()) {
        await api.deleteLibraryFile(result.id).catch(() => {});
        showToast(
          $t(
            'printers.incompatibleFile',
            'This file was sliced for {{slicedFor}}, but this printer is a {{printerModel}}',
            {
              slicedFor,
              printerModel,
            },
          ),
          'error',
        );
        return;
      }
      printAfterUpload = {
        id: result.id,
        filename: result.filename,
      };
    } catch {
      showToast($t('common.uploadFailed', 'Upload failed'), 'error');
    } finally {
      isDropUploading = false;
    }
  };
  const handleCardClick = (e: MouseEvent) => {
    if (viewMode !== 'compact' || selectionMode) return;
    const target = e.target as HTMLElement;
    if (target.closest('button, a, input, select, textarea, [role="button"]')) return;
    onOpenCompactCard?.(printer.id);
  };
  const footerActionButtonClass = '!h-8 !min-h-8 !px-2 !py-0';
  const footerIconButtonClass = '!h-8 !min-h-8 !w-8 !px-0 !py-0';
</script>

{#snippet plateStatusPill()}
  {#if plateStatus}<span
      class={`inline-flex flex-shrink-0 items-center rounded-full px-2 py-0.5 text-[10px] font-medium ${plateStatus.className}`}
    >
      {plateStatus.label}
    </span>{/if}
{/snippet}
{#snippet renderAmsSlotActions({
  amsId,
  slotId,
  loadTrayId,
  isRefreshing,
  includeRfid = true,
}: {
  amsId: number;
  slotId: number;
  loadTrayId: number;
  isRefreshing?: boolean;
  includeRfid?: boolean;
})}
  {@const printerBusy = isActivePrintState(status?.state)}

  {#if includeRfid}<button
      class={`w-full px-2 py-1.5 text-left text-xs flex items-center gap-2 rounded transition-colors ${hasPermission('printers:ams_rfid') ? 'text-white hover:bg-bambu-dark-tertiary' : 'text-bambu-gray/50 cursor-not-allowed'}`}
      onclick={(e) => {
        e.stopPropagation();
        if (printerBusy || !hasPermission('printers:ams_rfid')) return;
        refreshAmsSlotMutation.mutate({
          amsId,
          slotId,
        });
      }}
      disabled={printerBusy || isRefreshing || !hasPermission('printers:ams_rfid')}
      title={printerBusy
        ? $t('printers.bedJog.disabledWhilePrinting')
        : !hasPermission('printers:ams_rfid')
          ? $t('printers.permission.noAmsRfid')
          : undefined}
    >
      <RefreshCw class={`w-3 h-3 ${isRefreshing ? 'animate-spin' : ''}`} />
      {$t('printers.rfid.reread')}
    </button>{/if}
  <button
    class={`w-full px-2 py-1.5 text-left text-xs flex items-center gap-2 rounded transition-colors ${hasPermission('printers:control') ? 'text-white hover:bg-bambu-dark-tertiary' : 'text-bambu-gray/50 cursor-not-allowed'}`}
    onclick={(e) => {
      e.stopPropagation();
      if (printerBusy || !hasPermission('printers:control')) return;
      loadAmsTrayMutation.mutate({
        trayId: loadTrayId,
      });
    }}
    disabled={printerBusy || !hasPermission('printers:control')}
    title={printerBusy
      ? $t('printers.bedJog.disabledWhilePrinting')
      : !hasPermission('printers:control')
        ? $t('printers.permission.noControl')
        : undefined}
  >
    <LogIn class="w-3 h-3" />
    {$t('printers.ams.load')}
  </button>
  <button
    class={`w-full px-2 py-1.5 text-left text-xs flex items-center gap-2 rounded transition-colors ${hasPermission('printers:control') ? 'text-white hover:bg-bambu-dark-tertiary' : 'text-bambu-gray/50 cursor-not-allowed'}`}
    onclick={(e) => {
      e.stopPropagation();
      if (printerBusy || !hasPermission('printers:control')) return;
      unloadAmsMutation.mutate();
    }}
    disabled={printerBusy || !hasPermission('printers:control')}
    title={printerBusy
      ? $t('printers.bedJog.disabledWhilePrinting')
      : !hasPermission('printers:control')
        ? $t('printers.permission.noControl')
        : undefined}
  >
    <LogOut class="w-3 h-3" />
    {$t('printers.ams.unload')}
  </button>
{/snippet}
{#snippet printerActionsMenu()}
  <div bind:this={printerActionsMenuRef.current} class="relative flex-shrink-0">
    <Button
      variant="secondary"
      size="sm"
      onclick={() => (showMenu = !showMenu)}
      title={$t('common.moreActions')}
      class={footerIconButtonClass}
    >
      <MoreVertical class="w-4 h-4" />
    </Button>
    {#if showMenu}<div
        class="absolute left-0 bottom-full mb-2 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg z-20"
      >
        <button
          class={`w-full px-4 py-2 text-left text-sm flex items-center gap-2 ${hasPermission('printers:update') ? 'hover:bg-bambu-dark-tertiary' : 'opacity-50 cursor-not-allowed'}`}
          onclick={() => {
            if (!hasPermission('printers:update')) return;
            showEditModal = true;
            showMenu = false;
          }}
          title={!hasPermission('printers:update') ? $t('printers.permission.noEdit') : undefined}
        >
          <Pencil class="w-4 h-4" />
          {$t('common.edit')}
        </button>
        {#if isBambu}<button
            class="w-full px-4 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex items-center gap-2"
            onclick={() => {
              showPrinterInfo = true;
              showMenu = false;
            }}
          >
            <Info class="w-4 h-4" />
            {$t('printers.printerInformation')}
          </button>{/if}

        <button
          class={`w-full px-4 py-2 text-left text-sm flex items-center gap-2 ${hasPermission('printers:update') ? 'hover:bg-bambu-dark-tertiary' : 'opacity-50 cursor-not-allowed'}`}
          disabled={maintenanceMutation.isPending || !hasPermission('printers:update')}
          onclick={() => {
            if (!hasPermission('printers:update')) return;
            showMenu = false;
            if (printer.is_active !== false) {
              handleEnterMaintenance();
            } else {
              maintenanceMutation.mutate(true);
            }
          }}
          title={!hasPermission('printers:update') ? $t('printers.permission.noEdit') : undefined}
        >
          <Wrench class="w-4 h-4" />
          {printer.is_active !== false
            ? $t('printers.maintenance.menuEnter')
            : $t('printers.maintenance.menuExit')}
        </button>
        <button
          class="w-full px-4 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex items-center gap-2"
          onclick={() => {
            connectMutation.mutate();
            showMenu = false;
          }}
        >
          <RefreshCw class="w-4 h-4" />
          {$t('printers.reconnect')}
        </button>
        <button
          class="w-full px-4 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex items-center gap-2 disabled:opacity-50"
          disabled={forceRefreshMutation.isPending}
          onclick={() => {
            forceRefreshMutation.mutate();
            showMenu = false;
          }}
        >
          <RotateCw class={`w-4 h-4 ${forceRefreshMutation.isPending ? 'animate-spin' : ''}`} />
          {$t('printers.forceRefresh')}
        </button>
        {#if isBambu}<button
            class="w-full px-4 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex items-center gap-2"
            onclick={() => {
              showMQTTDebug = true;
              showMenu = false;
            }}
          >
            <Terminal class="w-4 h-4" />
            {$t('printers.mqttDebug')}
          </button>{/if}
        {#if isBambu}<button
            class="w-full px-4 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex items-center gap-2"
            onclick={() => {
              showDiagnostic = true;
              showMenu = false;
            }}
          >
            <Stethoscope class="w-4 h-4" />
            {$t('diagnostic.runButton')}
          </button>{/if}
        <button
          class={`w-full px-4 py-2 text-left text-sm flex items-center gap-2 ${hasPermission('printers:delete') ? 'text-red-700 dark:text-red-400 hover:bg-bambu-dark-tertiary' : 'text-red-700/50 dark:text-red-400/50 cursor-not-allowed'}`}
          onclick={() => {
            if (!hasPermission('printers:delete')) return;
            showDeleteConfirm = true;
            showMenu = false;
          }}
          title={!hasPermission('printers:delete') ? $t('printers.permission.noDelete') : undefined}
        >
          <Trash2 class="w-4 h-4" />
          {$t('common.delete')}
        </button>
      </div>{/if}
  </div>
{/snippet}
{#if !shouldHide}<Card
    id={`printer-card-${printer.id}`}
    class={`relative flex h-full flex-col ${isSelected ? 'ring-2 ring-bambu-green' : ''} ${selectionMode || viewMode === 'compact' ? 'cursor-pointer' : ''}`}
    onclick={handleCardClick}
    ondragenter={handleCardDragEnter}
    ondragover={handleCardDragOver}
    ondragleave={handleCardDragLeave}
    ondrop={handleCardDrop}
  >
    {#if selectionMode}<button
        type="button"
        aria-label={printer.name}
        aria-pressed={isSelected}
        class="absolute inset-0 z-20 flex items-start p-2"
        onclick={(e) => {
          e.stopPropagation();
          onToggleSelect?.(printer.id);
        }}
      >
        {#if isSelected}<CheckSquare class="w-5 h-5 text-bambu-green" />{:else}<Square
            class="w-5 h-5 text-bambu-gray"
          />{/if}
      </button>{/if}

    {#if isDraggingFile || isDropUploading}<div
        class={`absolute inset-0 z-10 rounded-xl border-2 border-dashed flex items-center justify-center transition-colors ${isDropUploading ? 'bg-bambu-green/10 border-bambu-green/50' : canDrop ? 'bg-bambu-green/10 border-bambu-green' : 'bg-red-50 dark:bg-red-500/10 border-red-300 dark:border-red-500/50'}`}
      >
        <div class="text-center">
          {#if isDropUploading}
            <Loader2 class="w-8 h-8 mx-auto mb-2 text-bambu-green animate-spin" />
            <p class="text-sm font-medium text-bambu-green">{$t('common.uploading', 'Uploading...')}</p>
          {:else}{#if canDrop}
              <PrinterIcon class="w-8 h-8 mx-auto mb-2 text-bambu-green" />
              <p class="text-sm font-medium text-bambu-green">
                {$t('printers.dropToPrint', 'Drop to print')}
              </p>
            {:else}
              <X class="w-8 h-8 mx-auto mb-2 text-red-600 dark:text-red-400" />
              <p class="text-sm font-medium text-red-700 dark:text-red-400">
                {$t('printers.cannotPrint', 'Printer busy')}
              </p>
            {/if}{/if}
        </div>
      </div>{/if}
    <CardContent class={`${cardSize >= 3 ? 'p-5' : ''} flex flex-1 flex-col`}>
      <div class={getSpacing()}>
        <div class="flex items-start justify-between gap-2">
          <div class="flex items-center gap-3 min-w-0 flex-1">
            <img
              src={getPrinterImage(printer.model)}
              alt={printer.model || $t('common.printer')}
              class={`object-contain rounded-lg flex-shrink-0 ${getImageSize()}`}
            />
            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-2">
                <div class="flex min-w-0 items-center gap-2">
                  <h3 class={`font-semibold text-white ${getTitleSize()}`}>{printer.name}</h3>
                  {#if printer.network_site}<span
                      class="shrink-0 rounded-full border border-bambu-green/40 bg-bambu-green/10 px-2 py-0.5 text-[10px] font-medium text-bambu-green"
                      title={`${printer.network_site.name} · ${printer.network_site.site_number}`}
                    >
                      {printer.network_site.name}
                    </span>{/if}

                  {#if viewMode === 'compact'}{#snippet compactAlerts()}
                      {@const hmsErrors =
                        isBambu && status?.connected && status.hms_errors
                          ? filterKnownHMSErrors(status.hms_errors)
                          : []}
                      {@const hasSevere = hmsErrors.some((e) => e.severity <= 2)}
                      {@const hasWarning = hmsErrors.length > 0}
                      {@const pipColor = !status?.connected
                        ? 'bg-status-error'
                        : hasSevere
                          ? 'bg-status-error'
                          : hasWarning
                            ? 'bg-status-warning'
                            : 'bg-status-ok'}
                      {@const pipTitle = !status?.connected
                        ? $t('printers.connection.offline')
                        : hasWarning
                          ? `${hmsErrors.length} HMS ${hmsErrors.length === 1 ? 'error' : 'errors'}`
                          : $t('printers.connection.connected')}
                      <div
                        class={`w-2 h-2 rounded-full flex-shrink-0 ${pipColor}`}
                        title={pipTitle}
                      ></div>{/snippet}{@render compactAlerts()}{/if}
                </div>
                {#if viewMode === 'compact' && showClearPlateButton}<button
                    type="button"
                    onclick={() => clearPlateMutation.mutate()}
                    disabled={clearPlateMutation.isPending || !hasPermission('printers:clear_plate')}
                    aria-label={$t('printers.plateStatus.markCleared')}
                    class="inline-flex h-5 w-5 flex-shrink-0 items-center justify-center rounded-md bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-300 dark:border-yellow-400/40 text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/30 transition-colors disabled:opacity-50"
                    title={!hasPermission('printers:clear_plate')
                      ? $t('printers.permission.noControl')
                      : $t('printers.plateStatus.markCleared')}
                  >
                    {#if clearPlateMutation.isPending}<Loader2
                        class="w-3 h-3 animate-spin"
                      />{:else}<PlateClearedIcon className="w-3 h-3" />{/if}
                  </button>{/if}
              </div>
              <p class="text-sm text-bambu-gray">
                {printer.model || 'Unknown Model'}

                {#if viewMode === 'expanded' && status?.nozzles && status.nozzles[0]?.nozzle_diameter}<span
                    class="text-bambu-gray"
                    title={status.nozzles[0].nozzle_type || 'Nozzle'}
                  >
                    {` · ${status.nozzles[0].nozzle_diameter} mm`}
                  </span>{/if}
                {#if viewMode === 'expanded' && maintenanceInfo && maintenanceInfo.total_print_hours > 0}<span
                    class="text-bambu-gray"
                  >
                    {' · '}
                    <Clock class="w-3 h-3 inline-block mr-1" />
                    {`${Math.round(maintenanceInfo.total_print_hours)} h`}
                  </span>{/if}
              </p>
            </div>
          </div>
        </div>

        {#if viewMode === 'expanded'}<div class="mt-2">
            <div class="flex flex-wrap items-center gap-2">
              {#if printer.is_active === false}<span
                  class="flex items-center gap-1.5 px-2 py-1 rounded-full text-xs bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400"
                  title={$t('printers.maintenance.subtitle')}
                >
                  <Wrench class="w-3 h-3" />
                  {$t('printers.maintenance.pillLabel')}
                </span>{:else}<span
                  class={`flex items-center gap-1.5 px-2 py-1 rounded-full text-xs ${status?.connected ? 'bg-status-ok/20 text-status-ok' : 'bg-status-error/20 text-status-error'}`}
                >
                  {#if status?.connected}<Link class="w-3 h-3" />{:else}<Unlink class="w-3 h-3" />{/if}
                  {status?.connected
                    ? $t('printers.connection.connected')
                    : $t('printers.connection.offline')}
                </span>{/if}

              {#if isBambu && printer.is_active !== false && !status?.connected}<button
                  onclick={() => (showDiagnostic = true)}
                  class="flex items-center gap-1 px-2 py-1 rounded-full text-xs cursor-pointer bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors"
                  title={$t('diagnostic.runButton')}
                >
                  <Stethoscope class="w-3 h-3" />
                  {$t('diagnostic.runButton')}
                </button>{/if}

              {#if status?.connected && status?.wired_network}<span
                  class="flex items-center gap-1 px-2 py-1 rounded-full text-xs bg-status-ok/20 text-status-ok"
                  title={$t('printers.connection.ethernet', 'Ethernet')}
                >
                  <Cable class="w-3 h-3" />
                  {$t('printers.connection.ethernet', 'Ethernet')}
                </span>{/if}

              {#if status?.connected && !status?.wired_network && wifiSignal != null}<span
                  class={`flex items-center gap-1 px-2 py-1 rounded-full text-xs ${wifiSignal >= -50 ? 'bg-status-ok/20 text-status-ok' : wifiSignal >= -60 ? 'bg-status-ok/20 text-status-ok' : wifiSignal >= -70 ? 'bg-status-warning/20 text-status-warning' : wifiSignal >= -80 ? 'bg-orange-500/20 text-orange-600' : 'bg-status-error/20 text-status-error'}`}
                  title={`WiFi: ${wifiSignal} dBm - ${$t(getWifiStrength(wifiSignal).labelKey)}`}
                >
                  <Signal class="w-3 h-3" />
                  {wifiSignal}dBm
                </span>{/if}

              {#if isBambu && status?.connected}{#snippet activeAlerts()}
                  {@const knownErrors = status.hms_errors ? filterKnownHMSErrors(status.hms_errors) : []}
                  <button
                    onclick={() => (showHMSModal = true)}
                    class={`flex items-center gap-1 px-2 py-1 rounded-full text-xs cursor-pointer hover:opacity-80 transition-opacity ${knownErrors.length > 0 ? (knownErrors.some((e) => e.severity <= 2) ? 'bg-status-error/20 text-status-error' : 'bg-status-warning/20 text-status-warning') : 'bg-status-ok/20 text-status-ok'}`}
                    title={knownErrors.length > 0
                      ? $t('printers.clickToViewHmsErrors')
                      : $t('printers.hmsStatusOk')}
                    aria-label={knownErrors.length > 0
                      ? $t('printers.viewHmsErrors', {
                          count: knownErrors.length,
                        })
                      : $t('printers.hmsStatusOk')}
                  >
                    <AlertTriangle class="w-3 h-3" />
                    {knownErrors.length > 0 ? knownErrors.length : 'OK'}
                  </button>{/snippet}{@render activeAlerts()}{/if}

              {#if maintenanceInfo}<button
                  onclick={() => navigate('/maintenance')}
                  class={`flex items-center gap-1 px-2 py-1 rounded-full text-xs cursor-pointer hover:opacity-80 transition-opacity ${maintenanceInfo.due_count > 0 ? 'bg-status-error/20 text-status-error' : maintenanceInfo.warning_count > 0 ? 'bg-status-warning/20 text-status-warning' : 'bg-status-ok/20 text-status-ok'}`}
                  title={maintenanceInfo.due_count > 0 || maintenanceInfo.warning_count > 0
                    ? `${maintenanceInfo.due_count > 0 ? `${maintenanceInfo.due_count} maintenance due` : ''}${maintenanceInfo.due_count > 0 && maintenanceInfo.warning_count > 0 ? ', ' : ''}${maintenanceInfo.warning_count > 0 ? `${maintenanceInfo.warning_count} due soon` : ''} - Click to view`
                    : $t('printers.maintenanceUpToDate')}
                  aria-label={maintenanceInfo.due_count > 0 || maintenanceInfo.warning_count > 0
                    ? undefined
                    : $t('printers.maintenanceUpToDate')}
                >
                  <Wrench class="w-3 h-3" />
                  {maintenanceInfo.due_count > 0 || maintenanceInfo.warning_count > 0
                    ? maintenanceInfo.due_count + maintenanceInfo.warning_count
                    : 'OK'}
                </button>{/if}

              {#if queueCount > 0}<button
                  onclick={() => navigate('/queue')}
                  class="flex items-center gap-1 px-2 py-1 rounded-full text-xs bg-indigo-100 dark:bg-indigo-500/20 text-indigo-700 dark:text-indigo-400 hover:opacity-80 transition-opacity"
                  title={$t('printers.queue.inQueue', {
                    count: queueCount,
                  })}
                >
                  <Layers class="w-3 h-3" />
                  {queueCount}
                </button>{/if}

              {#if checkPrinterFirmware && firmwareInfo?.current_version && firmwareInfo?.latest_version}<button
                  onclick={() => (showFirmwareModal = true)}
                  class={`flex items-center gap-1 px-2 py-1 rounded-full text-xs hover:opacity-80 transition-opacity ${firmwareInfo.update_available ? 'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400' : 'bg-status-ok/20 text-status-ok'}`}
                  title={firmwareInfo.update_available
                    ? $t('printers.firmwareUpdateAvailable', {
                        current: firmwareInfo.current_version,
                        latest: firmwareInfo.latest_version,
                      })
                    : $t('printers.firmwareUpToDate', {
                        version: firmwareInfo.current_version,
                      })}
                >
                  {#if firmwareInfo.update_available}<Download class="w-3 h-3" />{:else}<CheckCircle
                      class="w-3 h-3"
                    />{/if}
                  {firmwareInfo.current_version}
                </button>{:else}{#if status?.firmware_version}<span
                    class="flex items-center gap-1 px-2 py-1 rounded-full text-xs bg-bambu-dark-tertiary/50 text-bambu-gray"
                  >
                    {status.firmware_version}
                  </span>{/if}{/if}

              {#if status?.connected && ['X1C', 'X1', 'X1E', 'X2D', 'P2S', 'H2D', 'H2D Pro', 'H2C', 'H2S'].includes(printer.model ?? '')}<span
                  class={`flex items-center px-2 py-1 rounded-full text-xs ${status.door_open ? 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400' : 'bg-status-ok/20 text-status-ok'}`}
                  title={status.door_open ? $t('printers.door.open') : $t('printers.door.closed')}
                >
                  {#if status.door_open}<DoorOpen class="w-3 h-3" />{:else}<DoorClosed class="w-3 h-3" />{/if}
                </span>{/if}
            </div>
          </div>{/if}
      </div>

      {#if showDeleteConfirm}<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50">
          <Card class="w-full max-w-md mx-4">
            <CardContent>
              <div class="flex items-start gap-3 mb-4">
                <div class="p-2 rounded-full bg-red-100 dark:bg-red-500/20">
                  <AlertTriangle class="w-5 h-5 text-red-600 dark:text-red-400" />
                </div>
                <div>
                  <h3 class="text-lg font-semibold text-white">{$t('printers.confirm.deleteTitle')}</h3>
                  <p class="text-sm text-bambu-gray mt-1">
                    {$t('printers.confirm.deleteMessage', {
                      name: printer.name,
                    })}
                  </p>
                </div>
              </div>

              <div class="bg-bambu-dark rounded-lg p-3 mb-4">
                <label class="flex items-start gap-3 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={deleteArchives}
                    onchange={(e) => (deleteArchives = e.currentTarget.checked)}
                    class="mt-0.5 w-4 h-4 rounded border-bambu-gray bg-bambu-dark-secondary text-bambu-green focus:ring-bambu-green focus:ring-offset-0"
                  />
                  <div>
                    <span class="text-sm text-white">{$t('printers.deleteArchives')}</span>
                    <p class="text-xs text-bambu-gray mt-0.5">
                      {deleteArchives
                        ? $t('printers.confirm.deleteArchivesNote')
                        : $t('printers.confirm.keepArchivesNote')}
                    </p>
                  </div>
                </label>
              </div>

              <div class="flex justify-end gap-2">
                <Button
                  variant="secondary"
                  onclick={() => {
                    showDeleteConfirm = false;
                    deleteArchives = true;
                  }}
                >
                  {$t('common.cancel')}
                </Button>
                <Button
                  variant="danger"
                  onclick={() => {
                    deleteMutation.mutate({
                      deleteArchives,
                    });
                    showDeleteConfirm = false;
                    deleteArchives = true;
                  }}
                >
                  Delete
                </Button>
              </div>
            </CardContent>
          </Card>
        </div>{/if}

      {#if printer.is_active === false}
        {#if viewMode === 'compact'}<div
            class="mt-2 flex items-center gap-2 px-2 py-1.5 rounded-full bg-amber-50 dark:bg-amber-500/15 border border-amber-300 dark:border-amber-500/30"
          >
            <Wrench class="w-3 h-3 text-amber-600 dark:text-amber-400 shrink-0" />
            <span class="text-[11px] text-amber-700 dark:text-amber-400 font-medium truncate">
              {$t('printers.maintenance.pillLabel')}
            </span>
          </div>{:else}
          <div class="flex items-center gap-2 mb-2">
            <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
              {$t('printers.status.title', 'Status')}
            </span>
            <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
          </div>
          <div
            class="p-3 bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 rounded-[10px] flex items-center gap-3"
          >
            <Wrench class="w-6 h-6 text-amber-600 dark:text-amber-400 shrink-0" />
            <div class="flex-1 min-w-0">
              <p class="text-sm text-amber-700 dark:text-amber-400 font-medium">
                {$t('printers.maintenance.title')}
              </p>
              <p class="text-xs text-bambu-gray mt-0.5">
                {$t('printers.maintenance.subtitle')}
              </p>
            </div>
            <Button
              variant="secondary"
              size="sm"
              disabled={maintenanceMutation.isPending || !hasPermission('printers:update')}
              onclick={() => maintenanceMutation.mutate(true)}
              title={!hasPermission('printers:update') ? $t('printers.permission.noEdit') : undefined}
            >
              {$t('printers.maintenance.exitButton')}
            </Button>
          </div>
        {/if}
      {:else}{#if status?.connected}
          {#if viewMode === 'compact'}{#snippet printerAlerts()}
              {@const hmsErrors = isBambu && status.hms_errors ? filterKnownHMSErrors(status.hms_errors) : []}
              {@const hasProblem = normalizePrintState(status.state) === 'failed' || hmsErrors.length > 0}
              {@const compactProgress = isActivePrintState(status.state)
                ? Math.max(0, Math.min(100, status.progress || 0))
                : showClearPlateButton
                  ? 100
                  : hasProblem
                    ? 100
                    : 0}
              {@const isActiveCompactPrint = isActivePrintState(status.state)}
              {@const compactProgressClass = hasProblem
                ? 'bg-status-error'
                : normalizePrintState(status.state) === 'paused'
                  ? 'bg-status-warning'
                  : 'bg-bambu-green'}
              <div class="relative mt-2 flex items-center gap-2">
                <div class="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-bambu-dark-tertiary">
                  <div
                    class={`${compactProgressClass} h-1.5 rounded-full transition-all`}
                    style={inlineStyles({
                      width: `${compactProgress}%`,
                    })}
                  ></div>
                </div>
                <span
                  class={`w-9 shrink-0 text-right text-[11px] leading-none ${isActiveCompactPrint ? 'text-white' : 'text-bambu-gray'}`}
                >
                  {isActiveCompactPrint ? `${Math.round(compactProgress)}%` : '---%'}
                </span>
              </div>{/snippet}{@render printerAlerts()}{:else}
            <div class="flex items-center gap-2 mb-2">
              <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                {$t('printers.status.title', 'Status')}
              </span>
              <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
            </div>

            {#snippet currentJob()}
              {@const isActivePrint = !!(status.current_print && isActivePrintState(status.state))}
              {@const showRetainedPrint = !isActivePrint && needsPlateClear && retainedPrintJob}
              {@const printName = isActivePrint
                ? activePrintName
                : showRetainedPrint
                  ? retainedPrintJob?.name
                  : null}
              {@const coverUrl = isActivePrint
                ? status.cover_url
                : showRetainedPrint
                  ? retainedPrintJob?.coverUrl
                  : null}
              {@const progress = isActivePrint ? status.progress || 0 : showRetainedPrint ? 100 : 0}
              <div class="p-2 bg-bambu-dark rounded-[10px] relative overflow-hidden">
                {#if isBambu && capabilities.object_cancellation}<button
                    onclick={() => (showSkipObjectsModal = true)}
                    disabled={!isActivePrint ||
                      (status.printable_objects_count ?? 0) < 2 ||
                      !hasPermission('printers:control')}
                    class={`absolute top-2 right-2 p-1.5 rounded transition-colors z-10 ${isActivePrint && (status.printable_objects_count ?? 0) >= 2 && hasPermission('printers:control') ? 'text-bambu-gray hover:text-white hover:bg-white/10' : 'text-bambu-gray/30 cursor-not-allowed'}`}
                    title={!hasPermission('printers:control')
                      ? $t('printers.permission.noControl')
                      : !isActivePrint
                        ? $t('printers.skipObjects.onlyWhilePrinting')
                        : (status.printable_objects_count ?? 0) >= 2
                          ? $t('printers.skipObjects.tooltip')
                          : $t('printers.skipObjects.requiresMultiple')}
                  >
                    <SkipObjectsIcon className="w-4 h-4" />
                    {#if objectsData && objectsData.skipped_count > 0}<span
                        class="absolute -top-1 -right-1 min-w-[16px] h-4 px-1 flex items-center justify-center text-[10px] font-bold bg-red-500 text-white rounded-full"
                      >
                        {objectsData.skipped_count}
                      </span>{/if}
                  </button>{/if}
                <div class="flex items-stretch gap-2">
                  <CoverImage
                    url={coverUrl ?? null}
                    printName={printName || undefined}
                    className="w-24 h-24 max-[520px]:w-20 max-[520px]:h-20"
                  />
                  <div class="flex h-24 max-[520px]:h-20 min-w-0 flex-1 flex-col justify-between pt-1">
                    <div class="flex min-h-[18px] items-center gap-2 pr-8">
                      <p class="min-w-0 truncate text-sm text-bambu-gray">
                        {getStatusDisplay(status.state, status.stg_cur_name)}
                      </p>
                      {@render plateStatusPill()}
                    </div>
                    <p
                      class={`min-h-[18px] truncate pr-8 text-sm ${printName ? 'text-white' : 'text-bambu-gray/70'}`}
                    >
                      {printName || $t('printers.noActiveJob', 'No active job')}
                    </p>
                    <div class="flex h-3 items-center gap-2 text-sm">
                      <div class="h-1.5 min-w-0 flex-1 rounded-full bg-bambu-dark-tertiary">
                        <div
                          class={`${isActivePrint ? (normalizePrintState(status.state) === 'paused' ? 'bg-status-warning' : 'bg-bambu-green') : showRetainedPrint ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'} h-1.5 rounded-full transition-all`}
                          style={inlineStyles({
                            width: `${progress}%`,
                          })}
                        ></div>
                      </div>
                      <span
                        class={`w-9 shrink-0 pr-1 text-right text-[11px] leading-none ${isActivePrint || showRetainedPrint ? 'text-white' : 'text-bambu-gray'}`}
                      >
                        {isActivePrint || showRetainedPrint ? `${Math.round(progress)}%` : '---%'}
                      </span>
                    </div>
                    <div class="flex min-h-[16px] items-center gap-2 text-xs text-bambu-gray">
                      {#if isActivePrint}
                        {#if status.remaining_time != null && status.remaining_time > 0}
                          <span class="flex items-center gap-1">
                            <Clock class="w-3 h-3" />
                            {formatDuration(status.remaining_time * 60)}
                          </span>
                          <span
                            class="text-bambu-green font-medium"
                            title={$t('printers.estimatedCompletion')}
                          >
                            ETA {formatETA(status.remaining_time, timeFormat, $t)}
                          </span>
                        {/if}
                        {#if status.layer_num != null && status.total_layers != null && status.total_layers > 0}<span
                            class="flex items-center gap-1"
                          >
                            <Layers class="w-3 h-3" />
                            {status.layer_num}/{status.total_layers}
                          </span>{/if}
                        {#if currentPrintUser}<span
                            class="flex items-center gap-1"
                            title={`Started by ${currentPrintUser}`}
                          >
                            <User class="w-3 h-3" />
                            {currentPrintUser}
                          </span>{/if}
                      {:else}{#if lastPrint}<p
                            class="truncate"
                            title={lastPrint.print_name || lastPrint.filename}
                          >
                            Last: {lastPrint.print_name || lastPrint.filename}
                            {#if lastPrint.completed_at}<span class="ml-1 text-bambu-gray/60">
                                • {formatDateOnly(lastPrint.completed_at, {
                                  month: 'short',
                                  day: 'numeric',
                                })}
                              </span>{/if}
                          </p>{:else}<span>{$t('printers.readyToPrint')}</span>{/if}{/if}
                    </div>
                  </div>
                </div>
                <PrinterQueueWidget
                  printerId={printer.id}
                  printerModel={printer.model}
                  {loadedFilamentTypes}
                  {loadedFilaments}
                  variant="panelExtension"
                />
              </div>{/snippet}{@render currentJob()}
          {/if}

          {#if !isBambu && viewMode === 'expanded'}<div class="mt-2 flex items-stretch gap-1.5 flex-wrap">
              {#each [{ kind: 'nozzle', label: $t('printers.temperatures.nozzle'), value: status.temperatures?.nozzle, color: 'text-orange-400', heating: status.temperatures?.nozzle_heating, writable: capabilities.extruder_temperature }, { kind: 'bed', label: $t('printers.temperatures.bed'), value: status.temperatures?.bed, color: 'text-blue-400', heating: status.temperatures?.bed_heating, writable: capabilities.bed_temperature }, ...(status.temperatures?.chamber !== undefined ? [{ kind: 'chamber', label: $t('printers.temperatures.chamber'), value: status.temperatures?.chamber, color: 'text-green-400', heating: status.temperatures?.chamber_heating, writable: capabilities.chamber_temperature }] : [])].filter((sensor) => !sensor.writable) as sensor (sensor.kind)}
                <div
                  class="text-center px-2 py-1.5 bg-bambu-dark rounded-lg flex-1 flex flex-col justify-center items-center"
                >
                  <HeaterThermometer
                    className="w-3.5 h-3.5 mb-0.5"
                    color={sensor.color}
                    isHeating={sensor.heating ?? false}
                  />
                  <p class="text-xs text-bambu-gray-light">{sensor.label}</p>
                  <p class="text-sm text-white">
                    {typeof sensor.value === 'number' && Number.isFinite(sensor.value)
                      ? `${Math.round(sensor.value)}°C`
                      : '--'}
                  </p>
                </div>
              {/each}
            </div>{/if}
          {#if status.temperatures && viewMode === 'expanded' && (capabilities.extruder_temperature || capabilities.bed_temperature || capabilities.chamber_temperature)}{#snippet temperatureControls()}
              {@const nozzleHeating =
                status.temperatures?.nozzle_heating || status.temperatures?.nozzle_2_heating || false}
              {@const bedHeating = status.temperatures?.bed_heating || false}
              {@const chamberHeating = status.temperatures?.chamber_heating || false}
              {@const isDualNozzle =
                printer.nozzle_count === 2 || status.temperatures?.nozzle_2 !== undefined}
              {@const availableHeaterKinds = (() => {
                const kinds: HeaterSensorKind[] = [];
                if (capabilities.extruder_temperature) kinds.push('nozzle');
                if (capabilities.extruder_temperature && status.temperatures?.nozzle_2 !== undefined)
                  kinds.push('nozzle_2');
                if (capabilities.bed_temperature) kinds.push('bed');
                if (capabilities.chamber_temperature && status.temperatures?.chamber !== undefined)
                  kinds.push('chamber');
                return kinds;
              })()}
              {@const activeNozzle = status.active_extruder === 1 ? 'L' : 'R'}
              {@const leftNozzleSlot = status.nozzle_rack?.find((s) => s.id === 1)}
              {@const rightNozzleSlot = status.nozzle_rack?.find((s) => s.id === 0)}
              {@const singleNozzleSlot = rightNozzleSlot || leftNozzleSlot}
              {@const canUseStatusControls = status.connected && hasPermission('printers:control')}
              {@const statusControlTitle = canUseStatusControls
                ? undefined
                : $t('printers.permission.noControl')}
              {@const statusControlClass = `relative text-center px-2 py-1.5 bg-bambu-dark rounded-lg flex-1 flex flex-col justify-center items-center transition-colors ${canUseStatusControls ? 'cursor-pointer hover:bg-bambu-dark-tertiary' : 'cursor-default opacity-80'}`}
              {@const hasChamberFan = MODELS_WITH_CHAMBER_FAN.has(printer.model ?? '')}
              {@const fanItems = isBambu
                ? [
                    {
                      key: 'part',
                      label: $t('printers.fans.partCooling'),
                      value: status.cooling_fan_speed ?? 0,
                      Icon: Fan,
                      activeClass: 'text-cyan-600 dark:text-cyan-400',
                    },
                    {
                      key: 'aux',
                      label: $t('printers.fans.auxiliary'),
                      value: status.big_fan1_speed ?? 0,
                      Icon: Wind,
                      activeClass: 'text-blue-600 dark:text-blue-400',
                    },
                    ...(hasChamberFan
                      ? [
                          {
                            key: 'chamber',
                            label: $t('printers.fans.chamber'),
                            value: status.big_fan2_speed ?? 0,
                            Icon: AirVent,
                            activeClass: 'text-green-600 dark:text-green-400',
                          },
                        ]
                      : []),
                  ]
                : []}

              <div class="mt-2 flex items-stretch gap-1.5 flex-wrap">
                {#if capabilities.extruder_temperature}<div
                    class={statusControlClass}
                    title={statusControlTitle}
                  >
                    {#if canUseStatusControls}<button
                        type="button"
                        class="absolute inset-0 rounded-lg"
                        aria-label={$t('printers.temperatures.nozzle')}
                        onclick={() =>
                          canUseStatusControls &&
                          (statusControlMenu = statusControlMenu === 'nozzle-temp' ? null : 'nozzle-temp')}
                      ></button>{/if}
                    <button
                      type="button"
                      class="absolute top-0.5 right-0.5 p-0.5 rounded text-bambu-gray hover:text-white hover:bg-white/10 transition-colors"
                      title={$t('printers.heaterHistory.openLabel', 'View heater history')}
                      onclick={(e) => {
                        e.stopPropagation();
                        heaterHistoryModal = {
                          initialKind: 'nozzle',
                          availableKinds: availableHeaterKinds,
                        };
                      }}
                    >
                      <LineChartIcon class="w-2.5 h-2.5" />
                    </button>
                    <HeaterThermometer
                      className="w-3.5 h-3.5 mb-0.5"
                      color="text-orange-400"
                      isHeating={nozzleHeating}
                    />
                    {#if status.temperatures?.nozzle_2 !== undefined}
                      <p class="text-[9px] text-bambu-gray">L / R</p>
                      <p class="text-[11px] text-white">
                        {Math.round(status.temperatures?.nozzle || 0)}° / {Math.round(
                          status.temperatures?.nozzle_2 || 0,
                        )}°
                      </p>
                    {:else}{#if singleNozzleSlot}<NozzleSlotHoverCard
                          slot={singleNozzleSlot}
                          index={0}
                          activeStatus
                          filamentName={singleNozzleSlot.filament_id
                            ? filamentInfo?.[singleNozzleSlot.filament_id]?.name
                            : undefined}
                        >
                          <div class="cursor-default">
                            <p class="text-[9px] text-bambu-gray">{$t('printers.temperatures.nozzle')}</p>
                            <p class="text-[11px] text-white">
                              {Math.round(status.temperatures?.nozzle || 0)}°C
                            </p>
                          </div>
                        </NozzleSlotHoverCard>{:else}
                        <p class="text-[9px] text-bambu-gray">{$t('printers.temperatures.nozzle')}</p>
                        <p class="text-[11px] text-white">
                          {Math.round(status.temperatures?.nozzle || 0)}°C
                        </p>
                      {/if}{/if}
                    {#if statusControlMenu === 'nozzle-temp'}{#if isDualNozzle}<IndicatorControlPopover
                          title="Set Nozzle Temperatures"
                          widthClass="w-[300px]"
                          popoverWidth={300}
                          popoverHeight={260}
                          isPending={nozzleTemperatureMutation.isPending}
                          onClose={() => (statusControlMenu = null)}
                        >
                          <div class="grid grid-cols-2 gap-2 px-3 py-2.5">
                            <NozzleTemperatureControlBox
                              label="Left Temp"
                              current={status.temperatures?.nozzle}
                              target={status.temperatures?.nozzle_target}
                              isActive={activeNozzle === 'L'}
                              isPending={nozzleTemperatureMutation.isPending}
                              onSubmit={(target) =>
                                nozzleTemperatureMutation.mutate({
                                  target,
                                  nozzle: 1,
                                })}
                              options={buildPresetOptions(nozzleTempPresets, 'C')}
                            />
                            <NozzleTemperatureControlBox
                              label="Right Temp"
                              current={status.temperatures?.nozzle_2}
                              target={status.temperatures?.nozzle_2_target}
                              isActive={activeNozzle === 'R'}
                              isPending={nozzleTemperatureMutation.isPending}
                              onSubmit={(target) =>
                                nozzleTemperatureMutation.mutate({
                                  target,
                                  nozzle: 0,
                                })}
                              options={buildPresetOptions(nozzleTempPresets, 'C')}
                            />
                          </div>
                        </IndicatorControlPopover>{:else}<IndicatorControlPopover
                          title="Set Nozzle Temperature"
                          unit="°C"
                          customMin={0}
                          customMax={320}
                          isPending={nozzleTemperatureMutation.isPending}
                          options={buildPresetOptions(nozzleTempPresets, 'C')}
                          onClose={() => (statusControlMenu = null)}
                          onSubmit={(target) =>
                            nozzleTemperatureMutation.mutate({
                              target,
                              nozzle: status.active_extruder ?? 0,
                            })}
                        />{/if}{/if}
                  </div>{/if}
                {#if capabilities.bed_temperature}<div class={statusControlClass} title={statusControlTitle}>
                    {#if canUseStatusControls}<button
                        type="button"
                        class="absolute inset-0 rounded-lg"
                        aria-label={$t('printers.temperatures.bed')}
                        onclick={() =>
                          canUseStatusControls &&
                          (statusControlMenu = statusControlMenu === 'bed-temp' ? null : 'bed-temp')}
                      ></button>{/if}
                    <button
                      type="button"
                      class="absolute top-0.5 right-0.5 p-0.5 rounded text-bambu-gray hover:text-white hover:bg-white/10 transition-colors"
                      title={$t('printers.heaterHistory.openLabel', 'View heater history')}
                      onclick={(e) => {
                        e.stopPropagation();
                        heaterHistoryModal = {
                          initialKind: 'bed',
                          availableKinds: availableHeaterKinds,
                        };
                      }}
                    >
                      <LineChartIcon class="w-2.5 h-2.5" />
                    </button>
                    <HeaterThermometer
                      className="w-3.5 h-3.5 mb-0.5"
                      color="text-blue-400"
                      isHeating={bedHeating}
                    />
                    <p class="text-[9px] text-bambu-gray">{$t('printers.temperatures.bed')}</p>
                    <p class="text-[11px] text-white">
                      {Math.round(status.temperatures?.bed || 0)}°C
                    </p>
                    {#if statusControlMenu === 'bed-temp'}<IndicatorControlPopover
                        title="Set Bed Temperature"
                        unit="°C"
                        customMin={0}
                        customMax={140}
                        isPending={bedTemperatureMutation.isPending}
                        options={buildPresetOptions(bedTempPresets, 'C')}
                        onClose={() => (statusControlMenu = null)}
                        onSubmit={(target) => bedTemperatureMutation.mutate(target)}
                      />{/if}
                  </div>{/if}
                {#if capabilities.chamber_temperature && status.temperatures?.chamber !== undefined}{#snippet chamberControl()}
                    {@const hasChamberHeater = status.supports_chamber_heater === true}
                    <div
                      class={hasChamberHeater
                        ? statusControlClass
                        : 'relative text-center px-2 py-1.5 bg-bambu-dark rounded-lg flex-1 flex flex-col justify-center items-center'}
                      title={hasChamberHeater ? statusControlTitle : undefined}
                    >
                      {#if hasChamberHeater && canUseStatusControls}<button
                          type="button"
                          class="absolute inset-0 rounded-lg"
                          aria-label={$t('printers.temperatures.chamber')}
                          onclick={hasChamberHeater
                            ? () =>
                                canUseStatusControls &&
                                (statusControlMenu =
                                  statusControlMenu === 'chamber-temp' ? null : 'chamber-temp')
                            : undefined}
                        ></button>{/if}
                      <button
                        type="button"
                        class="absolute top-0.5 right-0.5 p-0.5 rounded text-bambu-gray hover:text-white hover:bg-white/10 transition-colors"
                        title={$t('printers.heaterHistory.openLabel', 'View heater history')}
                        onclick={(e) => {
                          e.stopPropagation();
                          heaterHistoryModal = {
                            initialKind: 'chamber',
                            availableKinds: availableHeaterKinds,
                          };
                        }}
                      >
                        <LineChartIcon class="w-2.5 h-2.5" />
                      </button>
                      <HeaterThermometer
                        className="w-3.5 h-3.5 mb-0.5"
                        color="text-green-400"
                        isHeating={chamberHeating}
                      />
                      <p class="text-[9px] text-bambu-gray">{$t('printers.temperatures.chamber')}</p>
                      <p class="text-[11px] text-white">
                        {Math.round(status.temperatures?.chamber || 0)}°C
                      </p>
                      {#if hasChamberHeater && statusControlMenu === 'chamber-temp'}<IndicatorControlPopover
                          title="Set Chamber Temperature"
                          unit="°C"
                          customMin={0}
                          customMax={60}
                          isPending={chamberTemperatureMutation.isPending}
                          options={buildPresetOptions(chamberTempPresets, 'C')}
                          onClose={() => (statusControlMenu = null)}
                          onSubmit={(target) => chamberTemperatureMutation.mutate(target)}
                        />{/if}
                    </div>{/snippet}{@render chamberControl()}{/if}

                {#if isBambu && capabilities.extruder_temperature && isDualNozzle}<DualNozzleHoverCard
                    leftSlot={leftNozzleSlot}
                    rightSlot={rightNozzleSlot}
                    {activeNozzle}
                    {filamentInfo}
                  >
                    <div
                      class={`relative text-center px-3 py-1.5 bg-bambu-dark rounded-lg h-full flex flex-col justify-center items-center transition-colors ${canUseStatusControls ? 'cursor-pointer hover:bg-bambu-dark-tertiary' : 'cursor-default opacity-80'}`}
                      title={canUseStatusControls
                        ? $t('printers.activeNozzle', {
                            nozzle: activeNozzle === 'L' ? $t('common.left') : $t('common.right'),
                          })
                        : statusControlTitle}
                    >
                      {#if canUseStatusControls}<button
                          type="button"
                          class="absolute inset-0 rounded-lg"
                          aria-label={$t('printers.temperatures.nozzle')}
                          onclick={() =>
                            canUseStatusControls &&
                            (statusControlMenu =
                              statusControlMenu === 'nozzle-select' ? null : 'nozzle-select')}
                        ></button>{/if}
                      <NozzleIcon className="w-3.5 h-3.5 mb-0.5 text-amber-600 dark:text-amber-400" />
                      <div class="flex items-center gap-2">
                        <span
                          class={`text-[11px] font-bold ${activeNozzle === 'L' ? 'text-amber-700 dark:text-amber-400' : 'text-gray-500'}`}
                        >
                          L{leftNozzleSlot?.nozzle_diameter ? ` ${leftNozzleSlot.nozzle_diameter}` : ''}
                        </span>
                        <span class="text-[9px] text-bambu-gray/40">·</span>
                        <span
                          class={`text-[11px] font-bold ${activeNozzle === 'R' ? 'text-amber-700 dark:text-amber-400' : 'text-gray-500'}`}
                        >
                          R{rightNozzleSlot?.nozzle_diameter ? ` ${rightNozzleSlot.nozzle_diameter}` : ''}
                        </span>
                      </div>
                      <p class="text-[9px] text-bambu-gray">{$t('printers.temperatures.nozzle')}</p>
                      {#if statusControlMenu === 'nozzle-select'}<IndicatorControlPopover
                          title="Set Nozzle Selection"
                          widthClass="w-[300px]"
                          popoverWidth={300}
                          popoverHeight={140}
                          isPending={selectExtruderMutation.isPending}
                          options={[
                            {
                              label: 'Left',
                              value: 1,
                            },
                            {
                              label: 'Right',
                              value: 0,
                            },
                          ]}
                          onClose={() => (statusControlMenu = null)}
                          onSubmit={(extruder) => selectExtruderMutation.mutate(extruder)}
                        />{/if}
                    </div>
                  </DualNozzleHoverCard>{/if}

                {#if isBambu && capabilities.extruder_temperature && status.nozzle_rack && status.nozzle_rack.some((s) => s.id >= 2)}<NozzleRackCard
                    slots={status.nozzle_rack}
                    {filamentInfo}
                  />{/if}
              </div>
              {#if fanItems.length > 0}<div class="mt-2 flex items-center gap-1.5">
                  {#each fanItems as { key, label, value, Icon, activeClass } (key)}
                    {@const active = value > 0}
                    <div
                      class={`relative px-2 py-1.5 bg-bambu-dark rounded-lg flex-1 min-w-0 flex items-center justify-center gap-1 transition-colors ${canUseStatusControls ? 'cursor-pointer hover:bg-bambu-dark-tertiary' : 'cursor-default opacity-80'}`}
                      title={canUseStatusControls ? label : statusControlTitle}
                    >
                      {#if canUseStatusControls}<button
                          type="button"
                          class="absolute inset-0 rounded-lg"
                          aria-label={label}
                          onclick={() =>
                            canUseStatusControls &&
                            (statusControlMenu = statusControlMenu === `fan-${key}` ? null : `fan-${key}`)}
                        ></button>{/if}
                      <Icon class={`w-3 h-3 shrink-0 ${active ? activeClass : 'text-bambu-gray/50'}`} />
                      <span
                        class={`text-[10px] leading-none ${active ? 'text-white' : 'text-bambu-gray/50'}`}
                      >
                        {value}%
                      </span>
                      {#if statusControlMenu === `fan-${key}`}<IndicatorControlPopover
                          title={`Set ${label} Speed`}
                          unit="%"
                          customMin={0}
                          customMax={100}
                          isPending={fanSpeedMutation.isPending}
                          options={buildPresetOptions(fanSpeedPresets, '%')}
                          onClose={() => (statusControlMenu = null)}
                          onSubmit={(speed) =>
                            fanSpeedMutation.mutate({
                              fan: key as 'part' | 'aux' | 'chamber',
                              speed,
                            })}
                        />{/if}
                    </div>
                  {/each}
                </div>{/if}
            {/snippet}{@render temperatureControls()}{/if}

          {#if viewMode === 'expanded' && showClearPlateButton}<button
              type="button"
              onclick={() => clearPlateMutation.mutate()}
              disabled={clearPlateMutation.isPending || !hasPermission('printers:clear_plate')}
              class="mt-2 w-full inline-flex items-center justify-center gap-2 px-3 py-1.5 rounded-lg bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-300 dark:border-yellow-400/40 text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/30 transition-colors text-xs font-medium disabled:opacity-50"
              title={!hasPermission('printers:clear_plate')
                ? $t('printers.permission.noControl')
                : $t('printers.plateStatus.markCleared')}
            >
              {#if clearPlateMutation.isPending}<Loader2
                  class="w-3 h-3 animate-spin"
                />{:else}<PlateClearedIcon className="w-4 h-4" />{/if}
              {$t('printers.plateStatus.markCleared')}
            </button>{/if}

          {#if viewMode === 'expanded'}{#snippet printControls()}
              {@const isPaused = printState === 'paused'}
              {@const isPrinting = isActivePrintState(status.state)}
              {@const canPause = printState === 'printing'}
              {@const isControlBusy =
                stopPrintMutation.isPending || pausePrintMutation.isPending || resumePrintMutation.isPending}
              {@const unavailablePrintActionClass =
                'bg-bambu-dark text-bambu-gray/50 cursor-not-allowed opacity-50'}
              {@const iconControlClass =
                'flex h-8 w-8 items-center justify-center rounded-lg text-xs font-medium transition-colors disabled:opacity-50 disabled:cursor-not-allowed'}
              {@const printControlClass =
                'flex h-8 w-20 items-center justify-center gap-1 px-2 rounded-lg text-xs font-medium transition-colors'}
              <div class="mt-3">
                <div class="flex items-center gap-2 mb-2">
                  <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                    {$t('printers.controls')}
                  </span>
                  <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
                </div>

                <div class="flex flex-wrap items-start justify-between gap-x-2 gap-y-2">
                  {#if isBambu}<div class="flex flex-wrap items-center gap-2 min-w-0">
                      <button
                        onclick={() => chamberLightMutation.mutate(!status.chamber_light)}
                        disabled={!status.connected ||
                          chamberLightMutation.isPending ||
                          !hasPermission('printers:control')}
                        class={`${iconControlClass} ${status.chamber_light ? 'bg-yellow-50 dark:bg-yellow-500/10 text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/20' : 'bg-bambu-dark text-bambu-gray/50 hover:bg-bambu-dark-tertiary hover:text-white'}`}
                        title={!hasPermission('printers:control')
                          ? $t('printers.permission.noControl')
                          : status.chamber_light
                            ? $t('printers.chamberLightOff')
                            : $t('printers.chamberLightOn')}
                      >
                        <ChamberLight on={status.chamber_light ?? false} className="w-4 h-4" />
                      </button>

                      {#if ['P2S', 'X2D', 'H2D', 'H2C', 'H2S'].includes(printer.model ?? '')}{#snippet airDuct()}
                          {@const isHeating = status.airduct_mode === 1}
                          {@const Icon = isHeating ? Flame : Snowflake}
                          {@const color = isHeating
                            ? 'text-orange-600 dark:text-orange-400'
                            : 'text-sky-600 dark:text-sky-400'}
                          {@const bg = isHeating
                            ? 'bg-orange-50 dark:bg-orange-500/10 text-orange-700 dark:text-orange-400 hover:bg-orange-500/20'
                            : 'bg-sky-50 dark:bg-sky-500/10 text-sky-700 dark:text-sky-400 hover:bg-sky-500/20'}
                          <div class="relative">
                            <button
                              onclick={() =>
                                (showAirductMenu = showAirductMenu === printer.id ? null : printer.id)}
                              disabled={!hasPermission('printers:control')}
                              class={`${iconControlClass} ${bg}`}
                              title={`${$t('printers.airduct.title')}: ${isHeating ? $t('printers.airduct.heating') : $t('printers.airduct.cooling')}`}
                            >
                              <Icon class={`w-4 h-4 ${color}`} />
                            </button>
                            {#if showAirductMenu === printer.id}
                              <div
                                class="fixed inset-0 z-40"
                                use:backdrop={() => (showAirductMenu = null)}
                              ></div>
                              <div
                                class="absolute bottom-full left-0 mb-1 z-50 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg py-1 min-w-[130px]"
                              >
                                {#each [{ mode: 'cooling', label: $t('printers.airduct.cooling'), modeId: 0 }, { mode: 'heating', label: $t('printers.airduct.heating'), modeId: 1 }] as const as { mode, label, modeId } (mode)}
                                  <button
                                    onclick={() => {
                                      airductMutation.mutate(mode);
                                      showAirductMenu = null;
                                    }}
                                    class={`w-full text-left px-3 py-1.5 text-xs transition-colors flex items-center gap-2 ${status.airduct_mode === modeId ? 'text-bambu-green bg-bambu-green/10' : 'text-white hover:bg-bambu-dark-tertiary'}`}
                                  >
                                    {#if mode === 'heating'}<Flame class="w-3 h-3" />{:else}<Snowflake
                                        class="w-3 h-3"
                                      />{/if}
                                    {label}
                                  </button>
                                {/each}
                              </div>
                            {/if}
                          </div>{/snippet}{@render airDuct()}{/if}

                      {#snippet bedJog()}
                        {@const canControl = hasPermission('printers:control')}
                        {@const disabled = isPrinting || !canControl}
                        {@const bambuIsPlateBelow = true}
                        {@const jogButtonClass =
                          'flex h-8 w-8 items-center justify-center rounded bg-indigo-100 dark:bg-indigo-500/15 text-indigo-700 dark:text-indigo-300 transition-colors hover:bg-indigo-200 dark:hover:bg-indigo-500/30 disabled:cursor-not-allowed disabled:opacity-50'}
                        {@const requestZJog = (direction: 1 | -1) => {
                          const signed = direction * bedJogStep * (bambuIsPlateBelow ? 1 : -1);
                          const warnedKey = `bambuddy.bedJog.warned.${printer.id}`;
                          const warned = (() => {
                            try {
                              return sessionStorage.getItem(warnedKey) === '1';
                            } catch {
                              return false;
                            }
                          })();
                          if (warned) {
                            bedJogMutation.mutate({
                              distance: signed,
                              force: true,
                            });
                          } else {
                            showNotHomedModal = {
                              distance: signed,
                            };
                          }
                        }}
                        {@const requestXyJog = (x: number, y: number) => {
                          xyJogMutation.mutate({
                            x,
                            y,
                          });
                        }}
                        {@const requestExtruderJog = (distance: number) => {
                          extruderJogMutation.mutate(distance);
                        }}
                        <div class="relative">
                          <button
                            onclick={() =>
                              (showBedJogMenu = showBedJogMenu === printer.id ? null : printer.id)}
                            {disabled}
                            class={`${iconControlClass} ${disabled ? 'bg-bambu-dark text-bambu-gray/50 cursor-not-allowed' : 'bg-indigo-50 dark:bg-indigo-500/10 text-indigo-700 dark:text-indigo-400 hover:bg-indigo-500/20'}`}
                            title={!canControl
                              ? $t('printers.permission.noControl')
                              : isPrinting
                                ? $t('printers.bedJog.disabledWhilePrinting')
                                : $t('printers.bedJog.title')}
                          >
                            <Move class="w-4 h-4" />
                          </button>
                          {#if showBedJogMenu === printer.id}
                            <div
                              class="fixed inset-0 z-40"
                              use:backdrop={() => (showBedJogMenu = null)}
                            ></div>
                            <div
                              class="absolute bottom-full left-0 mb-1 z-50 flex w-[216px] flex-col overflow-hidden rounded-xl border border-bambu-dark-tertiary bg-bambu-dark-secondary shadow-2xl"
                            >
                              <div class="shrink-0 px-3 py-2.5 text-center text-sm font-medium text-white">
                                {$t('printers.bedJog.title')}
                              </div>
                              <div class="h-px bg-bambu-dark-tertiary"></div>
                              <div class="flex justify-center px-3 py-2.5">
                                <div class="flex items-center justify-center gap-3">
                                  <div class="grid grid-cols-3 gap-1">
                                    <div></div>
                                    <button
                                      onclick={() => requestXyJog(0, bedJogStep)}
                                      disabled={xyJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Move Y forward"
                                    >
                                      <ArrowUp class="w-4 h-4" />
                                    </button>
                                    <div></div>
                                    <button
                                      onclick={() => requestXyJog(-bedJogStep, 0)}
                                      disabled={xyJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Move X left"
                                    >
                                      <ArrowLeft class="w-4 h-4" />
                                    </button>
                                    <button
                                      onclick={() => {
                                        showBedJogMenu = null;
                                        homeAxesMutation.mutate('all');
                                      }}
                                      disabled={homeAxesMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label={$t('printers.bedJog.homeZ')}
                                    >
                                      <Home class="w-4 h-4" />
                                    </button>
                                    <button
                                      onclick={() => requestXyJog(bedJogStep, 0)}
                                      disabled={xyJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Move X right"
                                    >
                                      <ArrowRight class="w-4 h-4" />
                                    </button>
                                    <div></div>
                                    <button
                                      onclick={() => requestXyJog(0, -bedJogStep)}
                                      disabled={xyJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Move Y back"
                                    >
                                      <ArrowDown class="w-4 h-4" />
                                    </button>
                                    <div></div>
                                  </div>
                                  <div class="flex flex-col items-center gap-1">
                                    <button
                                      onclick={() => requestZJog(-1)}
                                      disabled={bedJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label={$t('printers.bedJog.up')}
                                    >
                                      <ArrowUp class="w-4 h-4" />
                                    </button>
                                    <div class="flex h-8 w-8 items-center justify-center text-bambu-gray/80">
                                      <Layers class="w-4 h-4" />
                                    </div>
                                    <button
                                      onclick={() => requestZJog(1)}
                                      disabled={bedJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label={$t('printers.bedJog.down')}
                                    >
                                      <ArrowDown class="w-4 h-4" />
                                    </button>
                                  </div>
                                  <div class="flex flex-col items-center gap-1">
                                    <button
                                      onclick={() => requestExtruderJog(-bedJogStep)}
                                      disabled={extruderJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Retract filament"
                                    >
                                      <ArrowUp class="w-4 h-4" />
                                    </button>
                                    <div class="flex h-8 w-8 items-center justify-center text-bambu-gray/80">
                                      <span class="text-sm font-semibold leading-none">E</span>
                                    </div>
                                    <button
                                      onclick={() => requestExtruderJog(bedJogStep)}
                                      disabled={extruderJogMutation.isPending}
                                      class={jogButtonClass}
                                      aria-label="Extrude filament"
                                    >
                                      <ArrowDown class="w-4 h-4" />
                                    </button>
                                  </div>
                                </div>
                              </div>
                              <div class="h-px bg-bambu-dark-tertiary"></div>
                              <div class="px-3 pt-2.5 pb-3">
                                <div class="mb-1 text-[9px] uppercase tracking-wider text-bambu-gray/70">
                                  {$t('printers.bedJog.step')}
                                </div>
                                <div class="flex gap-1">
                                  {#each [1, 10, 50] as step (step)}
                                    <button
                                      onclick={() => (bedJogStep = step)}
                                      class={`flex-1 px-1 py-1 rounded text-[10px] transition-colors ${bedJogStep === step ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark text-bambu-gray hover:bg-bambu-dark-tertiary'}`}
                                    >
                                      {step}
                                    </button>
                                  {/each}
                                </div>
                              </div>
                            </div>
                          {/if}
                        </div>{/snippet}{@render bedJog()}

                      {#if isBambu && capabilities.plate_selection}<div
                          class={`inline-flex rounded-lg ${printer.plate_detection_enabled ? 'ring-1 ring-green-500' : ''}`}
                        >
                          <button
                            onclick={handleTogglePlateDetection}
                            disabled={!status.connected ||
                              plateDetectionMutation.isPending ||
                              !hasPermission('printers:update')}
                            class={`${iconControlClass} rounded-r-none ${printer.plate_detection_enabled ? 'bg-green-50 dark:bg-green-500/10 text-green-700 dark:text-green-400 hover:bg-green-500/20' : 'bg-bambu-dark text-bambu-gray/50 hover:bg-bambu-dark-tertiary hover:text-white'}`}
                            title={!hasPermission('printers:update')
                              ? $t('printers.plateDetection.noPermission')
                              : printer.plate_detection_enabled
                                ? $t('printers.plateDetection.enabledClick')
                                : $t('printers.plateDetection.disabledClick')}
                          >
                            {#if plateDetectionMutation.isPending}<Loader2
                                class="w-4 h-4 animate-spin"
                              />{:else}<ScanSearch class="w-4 h-4" />{/if}
                          </button>
                          <button
                            onclick={handleOpenPlateManagement}
                            disabled={!status.connected ||
                              isCheckingPlate ||
                              !hasPermission('printers:update')}
                            class={`flex h-8 w-8 items-center justify-center rounded-r-lg border-l border-bambu-dark-tertiary transition-colors disabled:opacity-50 disabled:cursor-not-allowed ${printer.plate_detection_enabled ? 'bg-green-50 dark:bg-green-500/10 text-green-700 dark:text-green-400 hover:bg-green-500/20' : 'bg-bambu-dark text-bambu-gray/50 hover:bg-bambu-dark-tertiary hover:text-white'}`}
                            title={!hasPermission('printers:update')
                              ? $t('printers.plateDetection.noPermission')
                              : $t('printers.plateDetection.manageCalibration')}
                          >
                            {#if isCheckingPlate}<Loader2 class="w-4 h-4 animate-spin" />{:else}<ChevronDown
                                class="w-4 h-4"
                              />{/if}
                          </button>
                        </div>{/if}

                      {#if isBambu && capabilities.speed_control}<div class="relative">
                          <button
                            data-testid="speed-control"
                            onclick={() => (showSpeedMenu = showSpeedMenu === printer.id ? null : printer.id)}
                            disabled={!isPrinting || !hasPermission('printers:control')}
                            class={`${iconControlClass} ${isPrinting ? 'bg-amber-50 dark:bg-amber-500/10 text-amber-700 dark:text-amber-400 hover:bg-amber-500/20' : 'bg-bambu-dark text-bambu-gray/50 cursor-not-allowed'}`}
                            title={isPrinting ? $t('printers.speed.title') : undefined}
                          >
                            <Gauge class="w-4 h-4" />
                          </button>
                          {#if showSpeedMenu === printer.id}
                            <div class="fixed inset-0 z-40" use:backdrop={() => (showSpeedMenu = null)}></div>
                            <div
                              class="absolute bottom-full left-0 mb-1 z-50 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg py-1 min-w-[130px]"
                            >
                              {#each [{ mode: 1, label: $t('printers.speed.silent') }, { mode: 2, label: $t('printers.speed.standard') }, { mode: 3, label: $t('printers.speed.sport') }, { mode: 4, label: $t('printers.speed.ludicrous') }] as const as { mode, label } (mode)}
                                <button
                                  onclick={() => {
                                    printSpeedMutation.mutate(mode);
                                    showSpeedMenu = null;
                                  }}
                                  class={`w-full text-left px-3 py-1.5 text-xs transition-colors ${status.speed_level === mode ? 'text-bambu-green bg-bambu-green/10' : 'text-white hover:bg-bambu-dark-tertiary'}`}
                                >
                                  {label}
                                </button>
                              {/each}
                            </div>
                          {/if}
                        </div>{/if}
                    </div>{/if}

                  <div class="ml-auto flex items-center justify-end gap-2 flex-shrink-0">
                    {#if isPaused ? capabilities.resume : capabilities.pause}{#snippet pauseControl()}
                        {@const pauseUnavailable =
                          (!canPause && !isPaused) || isControlBusy || !hasPermission('printers:control')}
                        <button
                          onclick={() => (isPaused ? (showResumeConfirm = true) : (showPauseConfirm = true))}
                          disabled={pauseUnavailable}
                          class={`
                          ${printControlClass}
                          ${pauseUnavailable ? unavailablePrintActionClass : isPaused ? 'bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30' : 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/30'}
                        `}
                          title={!hasPermission('printers:control')
                            ? $t('printers.permission.noControl')
                            : isPaused
                              ? $t('printers.resume')
                              : $t('printers.pause')}
                        >
                          {#if isPaused}<Play class="w-3 h-3" />{:else}<Pause class="w-3 h-3" />{/if}
                          {isPaused ? $t('printers.resume') : $t('printers.pause')}
                        </button>{/snippet}{@render pauseControl()}{/if}

                    {#if capabilities.cancel}{#snippet stopControl()}
                        {@const stopUnavailable =
                          !isPrinting || isControlBusy || !hasPermission('printers:control')}
                        <button
                          onclick={() => (showStopConfirm = true)}
                          disabled={stopUnavailable}
                          class={`
                          ${printControlClass}
                          ${stopUnavailable ? unavailablePrintActionClass : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400 hover:bg-red-500/30'}
                        `}
                          title={!hasPermission('printers:control')
                            ? $t('printers.permission.noControl')
                            : $t('printers.stop')}
                        >
                          <Square class="w-3 h-3" />
                          {$t('printers.stop')}
                        </button>{/snippet}{@render stopControl()}{/if}
                  </div>
                </div>
              </div>{/snippet}{@render printControls()}{/if}

          {#if isBambu && capabilities.ams && (amsData?.length > 0 || status.vt_tray.length > 0) && viewMode === 'expanded'}{#snippet filamentSlots()}
              {@const regularAms = amsData.filter((ams) => ams.tray.length > 1)}
              {@const htAms = amsData.filter((ams) => ams.tray.length === 1)}
              {@const isDualNozzle =
                printer.nozzle_count === 2 || status?.temperatures?.nozzle_2 !== undefined}
              {@const filamentSlotClass = 'min-w-14'}
              {@const isPrintingForMapping = isActivePrintState(status.state)}
              {@const activeMapping =
                isPrintingForMapping && Array.isArray(status.ams_mapping) ? status.ams_mapping : []}
              {@const getAmsCardStyle = (slotCount: number): Record<string, string | number> => {
                const boundedSlotCount = Math.max(1, slotCount);
                const gapCount = Math.max(0, boundedSlotCount - 1);
                const minWidth = `calc(${boundedSlotCount} * 3.5rem + ${gapCount} * 0.25rem + 1rem)`;
                return {
                  flex: `1 1 ${minWidth}`,
                  minWidth,
                };
              }}
              <div class="mt-3">
                <div class="flex items-center gap-2 mb-2">
                  <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                    {$t('printers.filaments')}
                  </span>
                  <AmsBackupBadge
                    state={status.ams_filament_backup}
                    onClick={() => (amsBackupModalOpen = true)}
                  />
                  <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
                </div>

                <div class="flex flex-wrap gap-2">
                  {#each regularAms as ams (ams.id)}
                    {@const mappedExtruderId = amsExtruderMap[String(ams.id)]}
                    {@const normalizedId = ams.id >= 128 ? ams.id - 128 : ams.id}
                    {@const extruderId = mappedExtruderId !== undefined ? mappedExtruderId : normalizedId}
                    {@const isLeftNozzle = extruderId === 1}
                    {@const isRightNozzle = extruderId === 0}
                    <div
                      style={inlineStyles(getAmsCardStyle(4))}
                      class="min-w-0 p-2 bg-bambu-dark rounded-[10px] space-y-1"
                    >
                      <div
                        class="flex w-full min-h-7 items-center justify-between gap-2 rounded-lg bg-bambu-dark-secondary px-2 py-1"
                      >
                        <div class="flex min-w-0 flex-1 items-center gap-1.5">
                          <AmsNameHoverCard
                            {ams}
                            printerId={printer.id}
                            label={getAmsLabel(ams.id, ams.tray.length)}
                            {amsLabels}
                            canEdit={hasPermission('printers:update')}
                            onSaved={refetchAmsLabels}
                          >
                            <span
                              class="block truncate text-[10px] text-white font-medium cursor-default select-none"
                            >
                              {amsLabels?.[ams.id] || getAmsLabel(ams.id, ams.tray.length)}
                            </span>
                          </AmsNameHoverCard>
                          {#if isDualNozzle && (isLeftNozzle || isRightNozzle)}<NozzleBadge
                              side={isLeftNozzle ? 'L' : 'R'}
                            />{/if}
                        </div>
                        {#if ams.humidity != null || ams.temp != null}<div
                            class="flex shrink-0 items-center gap-1.5"
                          >
                            {#if ams.humidity != null}<HumidityIndicator
                                humidity={ams.humidity}
                                goodThreshold={amsThresholds?.humidityGood}
                                fairThreshold={amsThresholds?.humidityFair}
                                onClick={() =>
                                  (amsHistoryModal = {
                                    amsId: ams.id,
                                    amsLabel: getAmsLabel(ams.id, ams.tray.length),
                                    mode: 'humidity',
                                  })}
                                compact
                              />{/if}
                            {#if ams.temp != null}<div class="mr-1">
                                <TemperatureIndicator
                                  temp={ams.temp}
                                  goodThreshold={amsThresholds?.tempGood}
                                  fairThreshold={amsThresholds?.tempFair}
                                  onClick={() =>
                                    (amsHistoryModal = {
                                      amsId: ams.id,
                                      amsLabel: getAmsLabel(ams.id, ams.tray.length),
                                      mode: 'temperature',
                                    })}
                                  compact
                                />
                              </div>{/if}

                            {#if status.supports_drying && isDryingModule(ams.module_type) && hasPermission('printers:control')}<button
                                disabled={!!(ams.dry_sf_reason?.length && ams.dry_time === 0)}
                                onclick={(e) => {
                                  if (ams.dry_time > 0) {
                                    stopDryingMutation.mutate(ams.id);
                                  } else if (dryingPopoverAmsId === ams.id) {
                                    dryingPopoverAmsId = null;
                                  } else {
                                    openDrying(ams, e.currentTarget);
                                  }
                                }}
                                class={`ml-1 flex items-center gap-0.5 px-1 py-0.5 rounded text-[9px] transition-colors ${ams.dry_time > 0 ? 'bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400' : ams.dry_sf_reason?.length ? 'bg-bambu-dark text-bambu-gray/50 cursor-not-allowed' : 'bg-bambu-dark text-bambu-gray hover:text-white hover:bg-bambu-dark/80'}`}
                                title={ams.dry_time > 0
                                  ? $t('printers.drying.stop')
                                  : ams.dry_sf_reason?.length
                                    ? $t('printers.drying.powerRequired')
                                    : $t('printers.drying.start')}
                              >
                                <Flame class="w-3 h-3" />
                              </button>{/if}
                          </div>{/if}
                      </div>

                      {#if ams.dry_time > 0}<div
                          class="flex items-center gap-2 rounded-lg bg-amber-50 dark:bg-amber-500/10 px-2 py-1 text-[9px]"
                        >
                          <Flame class="w-3 h-3 text-amber-600 dark:text-amber-400 shrink-0" />
                          <span class="text-amber-700 dark:text-amber-400 font-medium">
                            {$t('printers.drying.active')}
                          </span>
                          {#if ams.dry_filament && ams.dry_target_temp != null}<span
                              class="text-amber-700/80 dark:text-amber-300/70"
                            >
                              {$t('printers.drying.targetSummary', {
                                filament: ams.dry_filament,
                                temp: ams.dry_target_temp,
                              })}
                            </span>{/if}
                          <span class="text-amber-700/80 dark:text-amber-300/70">
                            {$t('printers.drying.timeRemaining', {
                              time: formatDryTime(ams.dry_time),
                            })}
                          </span>
                          <button
                            onclick={() => stopDryingMutation.mutate(ams.id)}
                            disabled={stopDryingMutation.isPending}
                            class="ml-auto text-amber-700 dark:text-amber-400 hover:text-amber-900 dark:hover:text-amber-300 transition-colors disabled:opacity-50"
                            title={$t('printers.drying.stop')}
                          >
                            <X class="w-3 h-3" />
                          </button>
                        </div>{/if}

                      <div class="grid w-full grid-cols-[repeat(4,minmax(3.5rem,1fr))] gap-1">
                        {#each [0, 1, 2, 3] as slotIdx (slotIdx)}
                          {@const tray = ams.tray[slotIdx] || ams.tray.find((t) => t.id === slotIdx)}
                          {@const hasFillLevel = tray?.tray_type && tray.remain >= 0}
                          {@const isEmpty = !tray?.tray_type}
                          {@const emptyKind = getEmptySlotKind(tray)}
                          {@const globalTrayId = ams.id * 4 + slotIdx}
                          {@const isActive = effectiveTrayNow === globalTrayId}
                          {@const cloudInfo = tray?.tray_info_idx ? filamentInfo?.[tray.tray_info_idx] : null}
                          {@const slotPreset = slotPresets?.[globalTrayId]}
                          {@const trayTag = (
                            tray?.tray_uuid ||
                            tray?.tag_uid ||
                            (printer.serial_number &&
                              getFallbackSpoolTag(printer.serial_number, ams.id, slotIdx))
                          )?.toUpperCase()}
                          {@const linkedSpool = trayTag ? linkedSpools?.[trayTag] : undefined}
                          {@const spoolmanFill = getSpoolmanFillLevel(linkedSpool)}
                          {@const slotAssignmentForFill =
                            spoolmanEnabled && !spoolmanLoading
                              ? spoolmanSlotAssignments?.find(
                                  (a) =>
                                    a.printer_id === printer.id &&
                                    a.ams_id === ams.id &&
                                    a.tray_id === slotIdx,
                                )
                              : undefined}
                          {@const slotSpoolForFill = slotAssignmentForFill
                            ? spoolmanSpools?.find((s) => s.id === slotAssignmentForFill.spoolman_spool_id)
                            : undefined}
                          {@const slotSpoolFill =
                            slotSpoolForFill && (slotSpoolForFill.label_weight ?? 0) > 0
                              ? Math.round(
                                  (Math.max(
                                    0,
                                    (slotSpoolForFill.label_weight ?? 0) - slotSpoolForFill.weight_used,
                                  ) /
                                    (slotSpoolForFill.label_weight ?? 1)) *
                                    100,
                                )
                              : null}
                          {@const inventoryAssignment = onGetAssignment?.(printer.id, ams.id, slotIdx)}
                          {@const inventoryFill = computeInventoryFill(inventoryAssignment?.spool)}
                          {@const resolvedInventoryFill =
                            inventoryFill === 0 && hasFillLevel && tray.remain > 0 ? null : inventoryFill}
                          {@const effectiveFill =
                            spoolmanFill ??
                            slotSpoolFill ??
                            resolvedInventoryFill ??
                            (hasFillLevel ? tray.remain : null)}
                          {@const fillSource =
                            spoolmanFill !== null || slotSpoolFill !== null
                              ? ('spoolman' as const)
                              : resolvedInventoryFill !== null
                                ? ('inventory' as const)
                                : hasFillLevel
                                  ? ('ams' as const)
                                  : undefined}
                          {@const filamentData = tray?.tray_type
                            ? {
                                vendor: (isBambuLabSpool(tray) ? 'Bambu Lab' : 'Generic') as
                                  'Bambu Lab' | 'Generic',
                                profile:
                                  slotPreset?.preset_name ||
                                  (slotSpoolForFill
                                    ? [
                                        slotSpoolForFill.brand,
                                        slotSpoolForFill.slicer_filament_name?.split('@')[0].trim() ||
                                          slotSpoolForFill.material,
                                      ]
                                        .filter(Boolean)
                                        .join(' ')
                                        .trim()
                                    : null) ||
                                  inventoryAssignment?.spool?.slicer_filament_name ||
                                  cloudInfo?.name ||
                                  tray.tray_sub_brands ||
                                  tray.tray_type,
                                colorName: getColorName(tray.tray_color || ''),
                                colorHex: tray.tray_color || null,
                                kFactor: formatKValue(tray.k),
                                fillLevel: effectiveFill,
                                trayUuid: tray.tray_uuid || null,
                                tagUid: tray.tag_uid || null,
                                fillSource,
                              }
                            : null}
                          {@const isRefreshing =
                            refreshingSlot?.amsId === ams.id && refreshingSlot?.slotId === slotIdx}
                          {@const activePrintSlotIdx = activeMapping.indexOf(globalTrayId)}
                          {@const activePrintSlotLabel =
                            activePrintSlotIdx >= 0 ? `P${activePrintSlotIdx + 1}` : null}
                          {#snippet slotVisual()}<div
                              class={`relative w-full bg-bambu-dark-secondary rounded-lg p-1 text-center ${isEmpty ? 'opacity-50' : ''} ${isActive ? 'ring-2 ring-bambu-green ring-offset-1 ring-offset-bambu-dark' : ''}`}
                            >
                              {#if activePrintSlotLabel}<span
                                  aria-label={$t('printers.activeJobSlot.ariaLabel', {
                                    n: activePrintSlotIdx + 1,
                                  })}
                                  title={$t('printers.activeJobSlot.title', {
                                    n: activePrintSlotIdx + 1,
                                  })}
                                  class="absolute top-0.5 right-0.5 px-1 py-px text-[8px] font-bold text-bambu-dark bg-bambu-green rounded pointer-events-none leading-none"
                                >
                                  {activePrintSlotLabel}
                                </span>{/if}

                              <FilamentSlotCircle
                                trayColor={tray?.tray_color}
                                trayType={tray?.tray_type}
                                {isEmpty}
                                {emptyKind}
                                slotNumber={slotIdx + 1}
                              />
                              <div class="text-[9px] text-white font-bold truncate">
                                {tray?.tray_type ||
                                  $t(emptyKind === 'reset' ? 'ams.slotUnconfigured' : 'ams.slotEmpty')}
                              </div>

                              <div class="mt-1 h-1.5 bg-black/30 rounded-full overflow-hidden">
                                {#if effectiveFill !== null && effectiveFill >= 0 && !isEmpty && tray}<div
                                    class="h-full rounded-full transition-all"
                                    style={inlineStyles({
                                      width: `${effectiveFill}%`,
                                      backgroundColor: getFillBarColor(effectiveFill),
                                    })}
                                  ></div>{/if}
                              </div>
                            </div>{/snippet}
                          <div class={`relative group w-full ${filamentSlotClass}`}>
                            {#if isRefreshing}<div
                                class="absolute inset-0 bg-bambu-dark-tertiary/80 rounded flex items-center justify-center z-20"
                              >
                                <RefreshCw class="w-4 h-4 text-bambu-green animate-spin" />
                              </div>{/if}

                            {#if filamentData}<FilamentHoverCard
                                data={filamentData}
                                spoolman={{
                                  enabled: spoolmanEnabled,
                                  linkedSpoolId:
                                    slotAssignmentForFill?.spoolman_spool_id ??
                                    (trayTag ? linkedSpools?.[trayTag]?.id : undefined),
                                  spoolmanUrl,
                                  syncMode: spoolmanSyncMode,
                                  onLinkSpool:
                                    spoolmanEnabled && !slotAssignmentForFill && !inventoryAssignment
                                      ? () => {
                                          const linkTag = (
                                            filamentData.trayUuid ||
                                            filamentData.tagUid ||
                                            (printer.serial_number &&
                                              getFallbackSpoolTag(printer.serial_number, ams.id, slotIdx))
                                          )?.toUpperCase();
                                          if (!linkTag) return;
                                          linkSpoolModal = {
                                            tagUid: filamentData.tagUid || linkTag,
                                            trayUuid: filamentData.trayUuid || '',
                                            printerId: printer.id,
                                            amsId: ams.id,
                                            trayId: slotIdx,
                                          };
                                        }
                                      : undefined,
                                  onUnlinkSpool: linkedSpool?.id
                                    ? () => unlinkSpoolMutation.mutate(linkedSpool.id)
                                    : undefined,
                                }}
                                inventory={(() => {
                                  if (spoolmanEnabled) {
                                    if (spoolmanLoading) return undefined;
                                    const slotAssignment = slotAssignmentForFill;
                                    const spoolmanSpool = slotSpoolForFill;
                                    return {
                                      assignedSpool: spoolmanSpool
                                        ? {
                                            id: spoolmanSpool.id,
                                            material: spoolmanSpool.material,
                                            brand: spoolmanSpool.brand ?? null,
                                            color_name: spoolmanSpool.color_name ?? null,
                                            remainingWeightGrams: spoolmanSpool.label_weight
                                              ? Math.max(
                                                  0,
                                                  Math.round(
                                                    spoolmanSpool.label_weight - spoolmanSpool.weight_used,
                                                  ),
                                                )
                                              : undefined,
                                          }
                                        : null,
                                      onAssignSpool: () =>
                                        (assignSpoolModal = {
                                          printerId: printer.id,
                                          amsId: ams.id,
                                          trayId: slotIdx,
                                          trayInfo: {
                                            type: tray?.tray_type || filamentData.profile,
                                            material: tray?.tray_type ?? undefined,
                                            profile: filamentData.profile,
                                            color: filamentData.colorHex || '',
                                            location: `${getAmsLabel(ams.id, ams.tray.length)} Slot ${slotIdx + 1}`,
                                          },
                                        }),
                                      onUnassignSpool:
                                        spoolmanSpool && !isBambuLabSpool(tray)
                                          ? () => onUnassignSpoolmanSpool?.(spoolmanSpool.id)
                                          : undefined,
                                      isAssigned: !!slotAssignment || isBambuLabSpool(tray),
                                    };
                                  }
                                  const assignment = onGetAssignment?.(printer.id, ams.id, slotIdx);
                                  return {
                                    assignedSpool: assignment?.spool
                                      ? {
                                          id: assignment.spool.id,
                                          material: assignment.spool.material,
                                          brand: assignment.spool.brand,
                                          color_name: assignment.spool.color_name,
                                          remainingWeightGrams: Math.max(
                                            0,
                                            Math.round(
                                              assignment.spool.label_weight - assignment.spool.weight_used,
                                            ),
                                          ),
                                        }
                                      : null,
                                    onAssignSpool: () =>
                                      (assignSpoolModal = {
                                        printerId: printer.id,
                                        amsId: ams.id,
                                        trayId: slotIdx,
                                        trayInfo: {
                                          type: tray?.tray_type || filamentData.profile,
                                          material: tray?.tray_type ?? undefined,
                                          profile: filamentData.profile,
                                          color: filamentData.colorHex || '',
                                          location: `${getAmsLabel(ams.id, ams.tray.length)} Slot ${slotIdx + 1}`,
                                        },
                                      }),
                                    onUnassignSpool:
                                      assignment && !isBambuLabSpool(tray)
                                        ? () => onUnassignSpool?.(printer.id, ams.id, slotIdx)
                                        : undefined,
                                    isAssigned: !!assignment || isBambuLabSpool(tray),
                                  };
                                })()}
                                configureSlot={{
                                  enabled: hasPermission('printers:control'),
                                  onConfigure: () =>
                                    (configureSlotModal = {
                                      amsId: ams.id,
                                      trayId: slotIdx,
                                      trayCount: ams.tray.length,
                                      trayType: tray?.tray_type || undefined,
                                      trayColor: tray?.tray_color || undefined,
                                      traySubBrands: tray?.tray_sub_brands || undefined,
                                      trayInfoIdx: tray?.tray_info_idx || undefined,
                                      extruderId: mappedExtruderId,
                                      caliIdx: tray?.cali_idx,
                                      savedPresetId: slotPreset?.preset_id,
                                    }),
                                }}
                              >
                                {#snippet actions()}{@render renderAmsSlotActions({
                                    amsId: ams.id,
                                    slotId: slotIdx,
                                    loadTrayId: ams.id * 4 + slotIdx,
                                    isRefreshing,
                                  })}{/snippet}
                                {@render slotVisual()}
                              </FilamentHoverCard>{:else}<EmptySlotHoverCard
                                kind={emptyKind ?? undefined}
                                configureSlot={{
                                  enabled: hasPermission('printers:control'),
                                  onConfigure: () =>
                                    (configureSlotModal = {
                                      amsId: ams.id,
                                      trayId: slotIdx,
                                      trayCount: ams.tray.length,
                                      extruderId: mappedExtruderId,
                                    }),
                                }}
                                onAssignSpool={() =>
                                  (assignSpoolModal = {
                                    printerId: printer.id,
                                    amsId: ams.id,
                                    trayId: slotIdx,
                                    trayInfo: {
                                      type: '',
                                      material: undefined,
                                      profile: '',
                                      color: '',
                                      location: `${getAmsLabel(ams.id, ams.tray.length)} Slot ${slotIdx + 1}`,
                                    },
                                  })}
                              >
                                {#snippet actions()}{@render renderAmsSlotActions({
                                    amsId: ams.id,
                                    slotId: slotIdx,
                                    loadTrayId: ams.id * 4 + slotIdx,
                                    isRefreshing,
                                  })}{/snippet}
                                {@render slotVisual()}
                              </EmptySlotHoverCard>{/if}
                          </div>
                        {/each}
                      </div>
                    </div>
                  {/each}

                  {#each htAms as ams (ams.id)}
                    {@const mappedExtruderId = amsExtruderMap[String(ams.id)]}
                    {@const normalizedId = ams.id >= 128 ? ams.id - 128 : ams.id}
                    {@const extruderId = mappedExtruderId !== undefined ? mappedExtruderId : normalizedId}
                    {@const isLeftNozzle = extruderId === 1}
                    {@const isRightNozzle = extruderId === 0}
                    {@const tray = ams.tray[0]}
                    {@const hasFillLevel = tray?.tray_type && tray.remain >= 0}
                    {@const isEmpty = !tray?.tray_type}
                    {@const emptyKind = getEmptySlotKind(tray)}
                    {@const globalTrayId = getGlobalTrayId(ams.id, tray?.id ?? 0, false)}
                    {@const isActive = effectiveTrayNow === globalTrayId}
                    {@const cloudInfo = tray?.tray_info_idx ? filamentInfo?.[tray.tray_info_idx] : null}
                    {@const slotPreset = slotPresets?.[globalTrayId]}
                    {@const htSlotId = tray?.id ?? 0}
                    {@const htTrayTag = (
                      tray?.tray_uuid ||
                      tray?.tag_uid ||
                      (printer.serial_number && getFallbackSpoolTag(printer.serial_number, ams.id, htSlotId))
                    )?.toUpperCase()}
                    {@const htLinkedSpool = htTrayTag ? linkedSpools?.[htTrayTag] : undefined}
                    {@const htSpoolmanFill = getSpoolmanFillLevel(htLinkedSpool)}
                    {@const htInventoryAssignment = onGetAssignment?.(printer.id, ams.id, htSlotId)}
                    {@const htInventoryFill = computeInventoryFill(htInventoryAssignment?.spool)}
                    {@const htResolvedInventoryFill =
                      htInventoryFill === 0 && hasFillLevel && tray.remain > 0 ? null : htInventoryFill}
                    {@const htSlotAssignmentForFill =
                      spoolmanEnabled && !spoolmanLoading
                        ? spoolmanSlotAssignments?.find(
                            (a) =>
                              a.printer_id === printer.id && a.ams_id === ams.id && a.tray_id === htSlotId,
                          )
                        : undefined}
                    {@const htSlotSpoolForFill = htSlotAssignmentForFill
                      ? spoolmanSpools?.find((s) => s.id === htSlotAssignmentForFill.spoolman_spool_id)
                      : undefined}
                    {@const htSlotSpoolFill =
                      htSlotSpoolForFill && (htSlotSpoolForFill.label_weight ?? 0) > 0
                        ? Math.round(
                            (Math.max(
                              0,
                              (htSlotSpoolForFill.label_weight ?? 0) - htSlotSpoolForFill.weight_used,
                            ) /
                              (htSlotSpoolForFill.label_weight ?? 1)) *
                              100,
                          )
                        : null}
                    {@const htEffectiveFill =
                      htSpoolmanFill ??
                      htSlotSpoolFill ??
                      htResolvedInventoryFill ??
                      (hasFillLevel ? tray.remain : null)}
                    {@const htFillSource =
                      htSpoolmanFill !== null || htSlotSpoolFill !== null
                        ? ('spoolman' as const)
                        : htResolvedInventoryFill !== null
                          ? ('inventory' as const)
                          : hasFillLevel
                            ? ('ams' as const)
                            : undefined}
                    {@const filamentData = tray?.tray_type
                      ? {
                          vendor: (isBambuLabSpool(tray) ? 'Bambu Lab' : 'Generic') as
                            'Bambu Lab' | 'Generic',
                          profile:
                            slotPreset?.preset_name ||
                            (htSlotSpoolForFill
                              ? [
                                  htSlotSpoolForFill.brand,
                                  htSlotSpoolForFill.slicer_filament_name?.split('@')[0].trim() ||
                                    htSlotSpoolForFill.material,
                                ]
                                  .filter(Boolean)
                                  .join(' ')
                                  .trim()
                              : null) ||
                            htInventoryAssignment?.spool?.slicer_filament_name ||
                            cloudInfo?.name ||
                            tray.tray_sub_brands ||
                            tray.tray_type,
                          colorName: getColorName(tray.tray_color || ''),
                          colorHex: tray.tray_color || null,
                          kFactor: formatKValue(tray.k),
                          fillLevel: htEffectiveFill,
                          trayUuid: tray.tray_uuid || null,
                          tagUid: tray.tag_uid || null,
                          fillSource: htFillSource,
                        }
                      : null}
                    {@const isHtRefreshing =
                      refreshingSlot?.amsId === ams.id && refreshingSlot?.slotId === htSlotId}
                    {@const htActivePrintSlotIdx = activeMapping.indexOf(globalTrayId)}
                    {@const htActivePrintSlotLabel =
                      htActivePrintSlotIdx >= 0 ? `P${htActivePrintSlotIdx + 1}` : null}
                    {#snippet slotVisual()}<div
                        class={`relative w-full bg-bambu-dark-secondary rounded-lg p-1 text-center ${isEmpty ? 'opacity-50' : ''} ${isActive ? 'ring-2 ring-bambu-green ring-offset-1 ring-offset-bambu-dark' : ''}`}
                      >
                        {#if htActivePrintSlotLabel}<span
                            aria-label={$t('printers.activeJobSlot.ariaLabel', {
                              n: htActivePrintSlotIdx + 1,
                            })}
                            title={$t('printers.activeJobSlot.title', {
                              n: htActivePrintSlotIdx + 1,
                            })}
                            class="absolute top-0.5 right-0.5 px-1 py-px text-[8px] font-bold text-bambu-dark bg-bambu-green rounded pointer-events-none leading-none"
                          >
                            {htActivePrintSlotLabel}
                          </span>{/if}

                        <FilamentSlotCircle
                          trayColor={tray?.tray_color}
                          trayType={tray?.tray_type}
                          {isEmpty}
                          {emptyKind}
                          slotNumber={1}
                        />
                        <div class="text-[9px] text-white font-bold truncate">
                          {tray?.tray_type ||
                            $t(emptyKind === 'reset' ? 'ams.slotUnconfigured' : 'ams.slotEmpty')}
                        </div>

                        <div class="mt-1 h-1.5 bg-black/30 rounded-full overflow-hidden">
                          {#if htEffectiveFill !== null && htEffectiveFill >= 0 && !isEmpty}<div
                              class="h-full rounded-full transition-all"
                              style={inlineStyles({
                                width: `${htEffectiveFill}%`,
                                backgroundColor: getFillBarColor(htEffectiveFill),
                              })}
                            ></div>{/if}
                        </div>
                      </div>{/snippet}
                    {@const htCardStyle = {
                      flex: '1 1 11rem',
                      minWidth: '11rem',
                    }}
                    <div
                      style={inlineStyles(htCardStyle)}
                      class="min-w-0 p-2 bg-bambu-dark rounded-[10px] space-y-1"
                    >
                      <div
                        class="flex w-full min-h-7 items-center gap-1.5 rounded-lg bg-bambu-dark-secondary px-2 py-1"
                      >
                        <div class="flex min-w-0 flex-1 items-center gap-1.5">
                          <AmsNameHoverCard
                            {ams}
                            printerId={printer.id}
                            label={getAmsLabel(ams.id, ams.tray.length)}
                            {amsLabels}
                            canEdit={hasPermission('printers:update')}
                            onSaved={refetchAmsLabels}
                          >
                            <span
                              class="block truncate text-[10px] text-white font-medium cursor-default select-none"
                            >
                              {amsLabels?.[ams.id] || getAmsLabel(ams.id, ams.tray.length)}
                            </span>
                          </AmsNameHoverCard>
                          {#if isDualNozzle && (isLeftNozzle || isRightNozzle)}<NozzleBadge
                              side={isLeftNozzle ? 'L' : 'R'}
                            />{/if}
                        </div>

                        {#if status.supports_drying && isDryingModule(ams.module_type) && hasPermission('printers:control')}<div
                            class="relative ml-auto"
                          >
                            <button
                              onclick={(e) => {
                                if (ams.dry_time > 0) {
                                  stopDryingMutation.mutate(ams.id);
                                } else if (dryingPopoverAmsId === ams.id) {
                                  dryingPopoverAmsId = null;
                                } else {
                                  openDrying(ams, e.currentTarget);
                                }
                              }}
                              class={`flex items-center gap-0.5 px-1 py-0.5 rounded text-[9px] transition-colors ${ams.dry_time > 0 ? 'bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400' : 'bg-bambu-dark text-bambu-gray hover:text-white hover:bg-bambu-dark/80'}`}
                              title={ams.dry_time > 0
                                ? $t('printers.drying.stop')
                                : $t('printers.drying.start')}
                            >
                              <Flame class="w-3 h-3" />
                            </button>
                          </div>{/if}
                      </div>

                      {#if ams.dry_time > 0}<div
                          class="flex items-center gap-1.5 overflow-hidden whitespace-nowrap rounded-lg bg-amber-50 dark:bg-amber-500/10 px-2 py-1 text-[9px]"
                        >
                          <Flame class="w-3 h-3 text-amber-600 dark:text-amber-400 shrink-0" />
                          {#if ams.dry_filament && ams.dry_target_temp != null}<span
                              class="text-amber-700/80 dark:text-amber-300/70 text-[8px] truncate"
                            >
                              {$t('printers.drying.targetSummary', {
                                filament: ams.dry_filament,
                                temp: ams.dry_target_temp,
                              })}
                            </span>{/if}
                          <span class="text-amber-700/80 dark:text-amber-300/70 text-[8px] truncate">
                            {formatDryTime(ams.dry_time)}
                          </span>
                          <button
                            onclick={() => stopDryingMutation.mutate(ams.id)}
                            disabled={stopDryingMutation.isPending}
                            class="ml-auto text-amber-700 dark:text-amber-400 hover:text-amber-900 dark:hover:text-amber-300 transition-colors disabled:opacity-50 shrink-0"
                            title={$t('printers.drying.stop')}
                          >
                            <X class="w-3 h-3" />
                          </button>
                        </div>{/if}

                      <div class="flex gap-1.5 max-[550px]:flex-col max-[550px]:items-start">
                        <div class="relative group min-w-14 flex-1">
                          {#if isHtRefreshing}<div
                              class="absolute inset-0 bg-bambu-dark-tertiary/80 rounded flex items-center justify-center z-20"
                            >
                              <RefreshCw class="w-4 h-4 text-bambu-green animate-spin" />
                            </div>{/if}

                          {#if filamentData}<FilamentHoverCard
                              data={filamentData}
                              spoolman={{
                                enabled: spoolmanEnabled,
                                linkedSpoolId:
                                  htSlotAssignmentForFill?.spoolman_spool_id ??
                                  (htTrayTag ? linkedSpools?.[htTrayTag]?.id : undefined),
                                spoolmanUrl,
                                syncMode: spoolmanSyncMode,
                                onLinkSpool:
                                  spoolmanEnabled && !htSlotAssignmentForFill && !htInventoryAssignment
                                    ? () => {
                                        const linkTag = (
                                          filamentData.trayUuid ||
                                          filamentData.tagUid ||
                                          (printer.serial_number &&
                                            getFallbackSpoolTag(printer.serial_number, ams.id, htSlotId))
                                        )?.toUpperCase();
                                        if (!linkTag) return;
                                        linkSpoolModal = {
                                          tagUid: filamentData.tagUid || linkTag,
                                          trayUuid: filamentData.trayUuid || '',
                                          printerId: printer.id,
                                          amsId: ams.id,
                                          trayId: htSlotId,
                                        };
                                      }
                                    : undefined,
                                onUnlinkSpool: htLinkedSpool?.id
                                  ? () => unlinkSpoolMutation.mutate(htLinkedSpool.id)
                                  : undefined,
                              }}
                              inventory={(() => {
                                if (spoolmanEnabled) {
                                  if (spoolmanLoading) return undefined;
                                  const slotAssignment = htSlotAssignmentForFill;
                                  const spoolmanSpool = htSlotSpoolForFill;
                                  return {
                                    assignedSpool: spoolmanSpool
                                      ? {
                                          id: spoolmanSpool.id,
                                          material: spoolmanSpool.material,
                                          brand: spoolmanSpool.brand ?? null,
                                          color_name: spoolmanSpool.color_name ?? null,
                                          remainingWeightGrams: spoolmanSpool.label_weight
                                            ? Math.max(
                                                0,
                                                Math.round(
                                                  spoolmanSpool.label_weight - spoolmanSpool.weight_used,
                                                ),
                                              )
                                            : undefined,
                                        }
                                      : null,
                                    onAssignSpool: () =>
                                      (assignSpoolModal = {
                                        printerId: printer.id,
                                        amsId: ams.id,
                                        trayId: htSlotId,
                                        trayInfo: {
                                          type: tray?.tray_type || filamentData.profile,
                                          material: tray?.tray_type ?? undefined,
                                          profile: filamentData.profile,
                                          color: filamentData.colorHex || '',
                                          location: getAmsLabel(ams.id, ams.tray.length),
                                        },
                                      }),
                                    onUnassignSpool:
                                      spoolmanSpool && !isBambuLabSpool(tray)
                                        ? () => onUnassignSpoolmanSpool?.(spoolmanSpool.id)
                                        : undefined,
                                    isAssigned: !!slotAssignment || isBambuLabSpool(tray),
                                  };
                                }
                                const assignment = onGetAssignment?.(printer.id, ams.id, htSlotId);
                                return {
                                  assignedSpool: assignment?.spool
                                    ? {
                                        id: assignment.spool.id,
                                        material: assignment.spool.material,
                                        brand: assignment.spool.brand,
                                        color_name: assignment.spool.color_name,
                                        remainingWeightGrams: Math.max(
                                          0,
                                          Math.round(
                                            assignment.spool.label_weight - assignment.spool.weight_used,
                                          ),
                                        ),
                                      }
                                    : null,
                                  onAssignSpool: () =>
                                    (assignSpoolModal = {
                                      printerId: printer.id,
                                      amsId: ams.id,
                                      trayId: htSlotId,
                                      trayInfo: {
                                        type: tray?.tray_type || filamentData.profile,
                                        material: tray?.tray_type ?? undefined,
                                        profile: filamentData.profile,
                                        color: filamentData.colorHex || '',
                                        location: getAmsLabel(ams.id, ams.tray.length),
                                      },
                                    }),
                                  onUnassignSpool:
                                    assignment && !isBambuLabSpool(tray)
                                      ? () => onUnassignSpool?.(printer.id, ams.id, htSlotId)
                                      : undefined,
                                  isAssigned: !!assignment || isBambuLabSpool(tray),
                                };
                              })()}
                              configureSlot={{
                                enabled: hasPermission('printers:control'),
                                onConfigure: () =>
                                  (configureSlotModal = {
                                    amsId: ams.id,
                                    trayId: htSlotId,
                                    trayCount: ams.tray.length,
                                    trayType: tray?.tray_type || undefined,
                                    trayColor: tray?.tray_color || undefined,
                                    traySubBrands: tray?.tray_sub_brands || undefined,
                                    trayInfoIdx: tray?.tray_info_idx || undefined,
                                    extruderId: mappedExtruderId,
                                    caliIdx: tray?.cali_idx,
                                    savedPresetId: slotPreset?.preset_id,
                                  }),
                              }}
                            >
                              {#snippet actions()}{@render renderAmsSlotActions({
                                  amsId: ams.id,
                                  slotId: htSlotId,
                                  loadTrayId: ams.id * 4 + htSlotId,
                                  isRefreshing: isHtRefreshing,
                                })}{/snippet}
                              {@render slotVisual()}
                            </FilamentHoverCard>{:else}<EmptySlotHoverCard
                              kind={emptyKind ?? undefined}
                              configureSlot={{
                                enabled: hasPermission('printers:control'),
                                onConfigure: () =>
                                  (configureSlotModal = {
                                    amsId: ams.id,
                                    trayId: htSlotId,
                                    trayCount: ams.tray.length,
                                    extruderId: mappedExtruderId,
                                  }),
                              }}
                              onAssignSpool={() =>
                                (assignSpoolModal = {
                                  printerId: printer.id,
                                  amsId: ams.id,
                                  trayId: htSlotId,
                                  trayInfo: {
                                    type: '',
                                    material: undefined,
                                    profile: '',
                                    color: '',
                                    location: getAmsLabel(ams.id, ams.tray.length),
                                  },
                                })}
                            >
                              {#snippet actions()}{@render renderAmsSlotActions({
                                  amsId: ams.id,
                                  slotId: htSlotId,
                                  loadTrayId: ams.id * 4 + htSlotId,
                                  isRefreshing: isHtRefreshing,
                                })}{/snippet}
                              {@render slotVisual()}
                            </EmptySlotHoverCard>{/if}
                        </div>

                        {#if ams.humidity != null || ams.temp != null}<div
                            class="flex flex-col justify-center gap-1 shrink-0 max-[550px]:w-full"
                          >
                            {#if ams.temp != null}<TemperatureIndicator
                                temp={ams.temp}
                                goodThreshold={amsThresholds?.tempGood}
                                fairThreshold={amsThresholds?.tempFair}
                                onClick={() =>
                                  (amsHistoryModal = {
                                    amsId: ams.id,
                                    amsLabel: getAmsLabel(ams.id, ams.tray.length),
                                    mode: 'temperature',
                                  })}
                                compact
                              />{/if}
                            {#if ams.humidity != null}<HumidityIndicator
                                humidity={ams.humidity}
                                goodThreshold={amsThresholds?.humidityGood}
                                fairThreshold={amsThresholds?.humidityFair}
                                onClick={() =>
                                  (amsHistoryModal = {
                                    amsId: ams.id,
                                    amsLabel: getAmsLabel(ams.id, ams.tray.length),
                                    mode: 'humidity',
                                  })}
                                compact
                              />{/if}
                          </div>{/if}
                      </div>
                    </div>
                  {/each}

                  {#if status.vt_tray.length > 0}<div
                      style={inlineStyles(getAmsCardStyle(status.vt_tray.length))}
                      class="min-w-0 p-2 bg-bambu-dark rounded-[10px] space-y-1"
                    >
                      <div
                        class="flex w-full min-h-7 items-center gap-1.5 rounded-lg bg-bambu-dark-secondary px-2 py-1"
                      >
                        <span class="block min-w-0 flex-1 truncate text-[10px] text-white font-medium">
                          {$t('printers.external')}
                        </span>
                      </div>
                      <div
                        class={`grid w-full ${status.vt_tray.length > 1 ? 'grid-cols-[repeat(2,minmax(3.5rem,1fr))]' : 'grid-cols-[minmax(3.5rem,1fr)]'} gap-1`}
                      >
                        {#each [...status.vt_tray].sort((a, b) => (a.id ?? 254) - (b.id ?? 254)) as extTray}
                          {@const extTrayId = extTray.id ?? 254}
                          {@const isExtActive = computeExtActive(effectiveTrayNow, isDualNozzle, extTrayId, status.active_extruder)}
                          {@const slotTrayId = extTrayId - 254}
                          {@const extLabel = isDualNozzle
                            ? extTrayId === 254
                              ? $t('printers.extL')
                              : $t('printers.extR')
                            : ''}
                          {@const extCloudInfo = extTray.tray_info_idx
                            ? filamentInfo?.[extTray.tray_info_idx]
                            : null}
                          {@const extSlotPreset = slotPresets?.[255 * 4 + slotTrayId]}
                          {@const extTrayTag = (
                            extTray.tray_uuid ||
                            extTray.tag_uid ||
                            (printer.serial_number &&
                              getFallbackSpoolTag(printer.serial_number, 255, slotTrayId))
                          )?.toUpperCase()}
                          {@const extLinkedSpool = extTrayTag ? linkedSpools?.[extTrayTag] : undefined}
                          {@const extSpoolmanFill = getSpoolmanFillLevel(extLinkedSpool)}
                          {@const extInventoryAssignment = onGetAssignment?.(printer.id, 255, slotTrayId)}
                          {@const extInventoryFill = computeInventoryFill(extInventoryAssignment?.spool)}
                          {@const extHasFillLevel = extTray.tray_type && extTray.remain >= 0}
                          {@const extResolvedInventoryFill =
                            extInventoryFill === 0 && extHasFillLevel && extTray.remain > 0
                              ? null
                              : extInventoryFill}
                          {@const extSlotAssignmentForFill =
                            spoolmanEnabled && !spoolmanLoading
                              ? spoolmanSlotAssignments?.find(
                                  (a) =>
                                    a.printer_id === printer.id &&
                                    a.ams_id === 255 &&
                                    a.tray_id === slotTrayId,
                                )
                              : undefined}
                          {@const extSlotSpoolForFill = extSlotAssignmentForFill
                            ? spoolmanSpools?.find((s) => s.id === extSlotAssignmentForFill.spoolman_spool_id)
                            : undefined}
                          {@const extSlotSpoolFill =
                            extSlotSpoolForFill && (extSlotSpoolForFill.label_weight ?? 0) > 0
                              ? Math.round(
                                  (Math.max(
                                    0,
                                    (extSlotSpoolForFill.label_weight ?? 0) - extSlotSpoolForFill.weight_used,
                                  ) /
                                    (extSlotSpoolForFill.label_weight ?? 1)) *
                                    100,
                                )
                              : null}
                          {@const extEffectiveFill =
                            extSpoolmanFill ??
                            extSlotSpoolFill ??
                            extResolvedInventoryFill ??
                            (extHasFillLevel ? extTray.remain : null)}
                          {@const extFillSource =
                            extSpoolmanFill !== null || extSlotSpoolFill !== null
                              ? ('spoolman' as const)
                              : extResolvedInventoryFill !== null
                                ? ('inventory' as const)
                                : extHasFillLevel
                                  ? ('ams' as const)
                                  : undefined}
                          {@const extFilamentData = {
                            vendor: (isBambuLabSpool(extTray) ? 'Bambu Lab' : 'Generic') as
                              'Bambu Lab' | 'Generic',
                            profile:
                              extSlotPreset?.preset_name ||
                              (extSlotSpoolForFill
                                ? [
                                    extSlotSpoolForFill.brand,
                                    extSlotSpoolForFill.slicer_filament_name?.split('@')[0].trim() ||
                                      extSlotSpoolForFill.material,
                                  ]
                                    .filter(Boolean)
                                    .join(' ')
                                    .trim()
                                : null) ||
                              extInventoryAssignment?.spool?.slicer_filament_name ||
                              extCloudInfo?.name ||
                              extTray.tray_sub_brands ||
                              extTray.tray_type ||
                              'Unknown',
                            colorName: getColorName(extTray.tray_color || ''),
                            colorHex: extTray.tray_color || null,
                            kFactor: formatKValue(extTray.k),
                            fillLevel: extEffectiveFill,
                            trayUuid: extTray.tray_uuid || null,
                            tagUid: extTray.tag_uid || null,
                            fillSource: extFillSource,
                          }}
                          {@const isEmpty = !extTray.tray_type}
                          {@const emptyKind = getEmptySlotKind(extTray)}
                          {#snippet extSlotContent()}<div
                              class={`w-full bg-bambu-dark-secondary rounded-lg p-1 text-center ${isEmpty ? 'opacity-50' : ''} ${isExtActive ? 'ring-2 ring-bambu-green ring-offset-1 ring-offset-bambu-dark' : ''}`}
                            >
                              <FilamentSlotCircle
                                trayColor={extTray.tray_color}
                                trayType={extTray.tray_type}
                                {isEmpty}
                                {emptyKind}
                                slotNumber={isDualNozzle ? (extTrayId === 254 ? 'L' : 'R') : slotTrayId + 1}
                              />
                              <div
                                class={`text-[9px] font-bold truncate ${isEmpty ? 'text-white/40' : 'text-white'}`}
                              >
                                {extTray.tray_type || $t('ams.slotEmpty')}
                              </div>
                              <div class="mt-1 h-1.5 bg-black/30 rounded-full overflow-hidden">
                                {#if extEffectiveFill !== null && extEffectiveFill >= 0 && !isEmpty}<div
                                    class="h-full rounded-full transition-all"
                                    style={inlineStyles({
                                      width: `${extEffectiveFill}%`,
                                      backgroundColor: getFillBarColor(extEffectiveFill),
                                    })}
                                  ></div>{/if}
                              </div>
                            </div>{/snippet}
                          {#key extTrayId}<div class={`relative group w-full ${filamentSlotClass}`}>
                              {#if !isEmpty}<FilamentHoverCard
                                  data={extFilamentData}
                                  spoolman={{
                                    enabled: spoolmanEnabled,
                                    linkedSpoolId:
                                      extSlotAssignmentForFill?.spoolman_spool_id ??
                                      (extTrayTag ? linkedSpools?.[extTrayTag]?.id : undefined),
                                    spoolmanUrl,
                                    syncMode: spoolmanSyncMode,
                                    onLinkSpool:
                                      spoolmanEnabled && !extSlotAssignmentForFill && !extInventoryAssignment
                                        ? () => {
                                            const linkTag = (
                                              extFilamentData.trayUuid ||
                                              extFilamentData.tagUid ||
                                              (printer.serial_number &&
                                                getFallbackSpoolTag(printer.serial_number, 255, slotTrayId))
                                            )?.toUpperCase();
                                            if (!linkTag) return;
                                            linkSpoolModal = {
                                              tagUid: extFilamentData.tagUid || linkTag,
                                              trayUuid: extFilamentData.trayUuid || '',
                                              printerId: printer.id,
                                              amsId: 255,
                                              trayId: slotTrayId,
                                            };
                                          }
                                        : undefined,
                                    onUnlinkSpool: extLinkedSpool?.id
                                      ? () => unlinkSpoolMutation.mutate(extLinkedSpool.id)
                                      : undefined,
                                  }}
                                  inventory={(() => {
                                    if (spoolmanEnabled) {
                                      if (spoolmanLoading) return undefined;
                                      const slotAssignment = extSlotAssignmentForFill;
                                      const spoolmanSpool = extSlotSpoolForFill;
                                      return {
                                        assignedSpool: spoolmanSpool
                                          ? {
                                              id: spoolmanSpool.id,
                                              material: spoolmanSpool.material,
                                              brand: spoolmanSpool.brand ?? null,
                                              color_name: spoolmanSpool.color_name ?? null,
                                              remainingWeightGrams: spoolmanSpool.label_weight
                                                ? Math.max(
                                                    0,
                                                    Math.round(
                                                      spoolmanSpool.label_weight - spoolmanSpool.weight_used,
                                                    ),
                                                  )
                                                : undefined,
                                            }
                                          : null,
                                        onAssignSpool: () =>
                                          (assignSpoolModal = {
                                            printerId: printer.id,
                                            amsId: 255,
                                            trayId: slotTrayId,
                                            trayInfo: {
                                              type: extTray.tray_type || extFilamentData.profile,
                                              material: extTray.tray_type ?? undefined,
                                              profile: extFilamentData.profile,
                                              color: extFilamentData.colorHex || '',
                                              location: extLabel || $t('printers.external'),
                                            },
                                          }),
                                        onUnassignSpool:
                                          spoolmanSpool && !isBambuLabSpool(extTray)
                                            ? () => onUnassignSpoolmanSpool?.(spoolmanSpool.id)
                                            : undefined,
                                        isAssigned: !!slotAssignment || isBambuLabSpool(extTray),
                                      };
                                    }
                                    const assignment = onGetAssignment?.(printer.id, 255, slotTrayId);
                                    return {
                                      assignedSpool: assignment?.spool
                                        ? {
                                            id: assignment.spool.id,
                                            material: assignment.spool.material,
                                            brand: assignment.spool.brand,
                                            color_name: assignment.spool.color_name,
                                            remainingWeightGrams: Math.max(
                                              0,
                                              Math.round(
                                                assignment.spool.label_weight - assignment.spool.weight_used,
                                              ),
                                            ),
                                          }
                                        : null,
                                      onAssignSpool: () =>
                                        (assignSpoolModal = {
                                          printerId: printer.id,
                                          amsId: 255,
                                          trayId: slotTrayId,
                                          trayInfo: {
                                            type: extTray.tray_type || extFilamentData.profile,
                                            material: extTray.tray_type ?? undefined,
                                            profile: extFilamentData.profile,
                                            color: extFilamentData.colorHex || '',
                                            location: extLabel || $t('printers.external'),
                                          },
                                        }),
                                      onUnassignSpool:
                                        assignment && !isBambuLabSpool(extTray)
                                          ? () => onUnassignSpool?.(printer.id, 255, slotTrayId)
                                          : undefined,
                                      isAssigned: !!assignment || isBambuLabSpool(extTray),
                                    };
                                  })()}
                                  configureSlot={{
                                    enabled: hasPermission('printers:control'),
                                    onConfigure: () =>
                                      (configureSlotModal = {
                                        amsId: 255,
                                        trayId: slotTrayId,
                                        trayCount: 1,
                                        trayType: extTray.tray_type || undefined,
                                        trayColor: extTray.tray_color || undefined,
                                        traySubBrands: extTray.tray_sub_brands || undefined,
                                        trayInfoIdx: extTray.tray_info_idx || undefined,
                                        extruderId: isDualNozzle ? (extTrayId === 254 ? 1 : 0) : undefined,
                                        caliIdx: extTray.cali_idx,
                                        savedPresetId: extSlotPreset?.preset_id,
                                      }),
                                  }}
                                >
                                  {#snippet actions()}{@render renderAmsSlotActions({
                                      amsId: 255,
                                      slotId: slotTrayId,
                                      loadTrayId: extTrayId,
                                      includeRfid: false,
                                    })}{/snippet}
                                  {@render extSlotContent()}
                                </FilamentHoverCard>{:else}<EmptySlotHoverCard
                                  kind={emptyKind ?? undefined}
                                  configureSlot={{
                                    enabled: hasPermission('printers:control'),
                                    onConfigure: () =>
                                      (configureSlotModal = {
                                        amsId: 255,
                                        trayId: slotTrayId,
                                        trayCount: 1,
                                        extruderId: isDualNozzle ? (extTrayId === 254 ? 1 : 0) : undefined,
                                      }),
                                  }}
                                  onAssignSpool={() =>
                                    (assignSpoolModal = {
                                      printerId: printer.id,
                                      amsId: 255,
                                      trayId: slotTrayId,
                                      trayInfo: {
                                        type: '',
                                        material: undefined,
                                        profile: '',
                                        color: '',
                                        location: `External Slot ${slotTrayId + 1}`,
                                      },
                                    })}
                                >
                                  {#snippet actions()}{@render renderAmsSlotActions({
                                      amsId: 255,
                                      slotId: slotTrayId,
                                      loadTrayId: extTrayId,
                                      includeRfid: false,
                                    })}{/snippet}
                                  {@render extSlotContent()}
                                </EmptySlotHoverCard>{/if}
                            </div>{/key}
                        {/each}
                      </div>
                    </div>{/if}
                </div>
              </div>{/snippet}{@render filamentSlots()}{/if}
        {/if}{/if}

      {#if viewMode === 'expanded'}<div class="mt-auto">
          {#if smartPlug}<div class="pt-3">
              <div class="flex items-center gap-2 mb-2">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('printers.power', 'Power')}
                </span>
                <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
              </div>
              <div class="flex items-center gap-2 rounded-[10px] bg-bambu-dark p-2">
                <div class="flex items-center gap-2 min-w-0 pl-1">
                  <Zap class="w-4 h-4 text-bambu-gray flex-shrink-0" />
                  <span class="text-sm text-white truncate">{smartPlug.name}</span>
                  <span
                    class="px-1.5 py-0.5 rounded-full bg-bambu-dark-tertiary text-bambu-gray text-[10px] font-medium flex-shrink-0"
                    title={$t('smartPlugs.power')}
                  >
                    {plugStatus?.energy?.power !== null && plugStatus?.energy?.power !== undefined
                      ? `${Math.round(plugStatus.energy.power)}W`
                      : '--'}
                  </span>
                </div>

                <div class="flex-1"></div>

                <div class="flex items-center gap-2">
                  <button
                    onclick={() => toggleAutoOffMutation.mutate(!smartPlug.auto_off)}
                    disabled={toggleAutoOffMutation.isPending ||
                      smartPlug.auto_off_executed ||
                      !hasPermission('smart_plugs:control')}
                    title={!hasPermission('smart_plugs:control')
                      ? $t('printers.permission.noSmartPlugControl')
                      : smartPlug.auto_off_executed
                        ? $t('printers.autoOffExecuted')
                        : $t('printers.autoOffAfterPrint')}
                    class={`flex h-8 w-8 flex-shrink-0 items-center justify-center rounded-lg text-xs font-bold transition-colors disabled:opacity-50 disabled:cursor-not-allowed ${!hasPermission('smart_plugs:control') ? 'bg-bambu-dark-tertiary/50 text-bambu-gray/50' : smartPlug.auto_off || smartPlug.auto_off_executed ? 'bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30' : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary/80'}`}
                  >
                    <Clock class="w-4 h-4" />
                  </button>
                  <button
                    onclick={() => {
                      if (plugStatus?.state === 'ON') {
                        showPowerOffConfirm = true;
                      } else {
                        showPowerOnConfirm = true;
                      }
                    }}
                    disabled={powerControlMutation.isPending || !hasPermission('smart_plugs:control')}
                    class={`flex h-8 w-8 flex-shrink-0 items-center justify-center rounded-lg text-xs transition-colors disabled:opacity-50 disabled:cursor-not-allowed ${!hasPermission('smart_plugs:control') ? 'bg-bambu-dark-tertiary/50 text-bambu-gray/50' : plugStatus?.state === 'ON' ? 'bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30' : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary/80'}`}
                    title={!hasPermission('smart_plugs:control')
                      ? $t('printers.permission.noSmartPlugControl')
                      : plugStatus?.state === 'ON'
                        ? 'Turn off'
                        : 'Turn on'}
                  >
                    <Zap class="w-4 h-4" />
                  </button>
                </div>
              </div>

              {#if scriptPlugs && scriptPlugs.length > 0}<div class="flex items-center gap-2 mt-2">
                  <Home class="w-3.5 h-3.5 text-blue-600 dark:text-blue-400 flex-shrink-0" />
                  <span class="text-xs text-bambu-gray">HA:</span>
                  <div class="h-[2px] w-5 bg-bambu-dark-tertiary/50"></div>
                  <div class="flex flex-wrap gap-1">
                    {#each scriptPlugs as script (script.id)}
                      {@const isScript = script.ha_entity_id?.startsWith('script.')}
                      <button
                        onclick={() => {
                          if (isScript) {
                            runScriptMutation.mutate({
                              id: script.id,
                              action: 'on',
                            });
                          } else {
                            haToggleConfirm = script;
                          }
                        }}
                        disabled={runScriptMutation.isPending}
                        title={`${isScript ? 'Run' : 'Toggle'} ${script.ha_entity_id}`}
                        class="px-2 py-0.5 text-xs bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 hover:bg-blue-500/30 rounded transition-colors flex items-center gap-1"
                      >
                        <Play class="w-2.5 h-2.5" />
                        {script.name}
                      </button>
                    {/each}
                  </div>
                </div>{/if}
            </div>{/if}

          <div class="pt-4">
            <div class="mb-3 h-[2px] bg-bambu-dark-tertiary"></div>
            <div class="flex items-center justify-between gap-2">
              {@render printerActionsMenu()}
              <div class="flex items-center justify-end gap-2 flex-wrap">
                {#if capabilities.camera}<Button
                    variant="secondary"
                    size="sm"
                    onclick={() => {
                      if (cameraViewMode === 'embedded' && onOpenEmbeddedCamera) {
                        onOpenEmbeddedCamera(printer.id, printer.name);
                      } else {
                        const saved = localStorage.getItem('cameraWindowState');
                        const state = saved
                          ? JSON.parse(saved)
                          : {
                              width: 640,
                              height: 400,
                            };
                        const features = [
                          `width=${state.width}`,
                          `height=${state.height}`,
                          state.left !== undefined ? `left=${state.left}` : '',
                          state.top !== undefined ? `top=${state.top}` : '',
                          'menubar=no,toolbar=no,location=no,status=no',
                        ]
                          .filter(Boolean)
                          .join(',');
                        window.open(`/camera/${printer.id}`, `camera-${printer.id}`, features);
                      }
                    }}
                    disabled={!status?.connected || !hasPermission('camera:view')}
                    title={!hasPermission('camera:view')
                      ? $t('printers.permission.noCamera')
                      : cameraViewMode === 'embedded'
                        ? $t('printers.openCameraOverlay')
                        : $t('printers.openCameraWindow')}
                    class={footerIconButtonClass}
                  >
                    <Video class="w-4 h-4" />
                  </Button>{/if}
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => (showFileManager = true)}
                  disabled={!isConnected || !hasPermission('printers:files')}
                  title={!hasPermission('printers:files')
                    ? $t('printers.permission.noFiles')
                    : $t('printers.browseFiles')}
                  class={footerIconButtonClass}
                >
                  <HardDrive class="w-4 h-4" />
                </Button>
                {#if isConnected && !isActivePrintState(status?.state) && capabilities.start_print && (capabilities.upload_gcode || capabilities.upload_3mf)}<Button
                    size="sm"
                    onclick={() => (showUploadForPrint = true)}
                    disabled={!hasPermission('library:upload') || !hasPermission('queue:create')}
                    title={!hasPermission('library:upload')
                      ? $t('fileManager.noPermissionUpload')
                      : !hasPermission('queue:create')
                        ? $t('fileManager.noPermissionAddToQueue')
                        : $t('common.print')}
                    class={`${footerActionButtonClass} !bg-bambu-green hover:!bg-bambu-green/80 !text-white`}
                  >
                    <PrinterIcon class="w-4 h-4" />
                    {$t('common.print')}
                  </Button>{/if}
                {#if printer.provider === 'moonraker' && capabilities.emergency_stop && hasPermission('printers:control')}<Button
                    variant="danger"
                    size="sm"
                    onclick={() => (showEmergencyStopConfirm = true)}
                    class="!min-h-11 !px-3 !py-2"
                  >
                    <AlertTriangle class="w-4 h-4" />
                    {$t('printers.emergencyStop')}
                  </Button>{/if}
              </div>
            </div>
          </div>
        </div>{/if}
    </CardContent>

    {#if showFileManager}<FileManagerModal
        printerId={printer.id}
        printerName={printer.name}
        provider={printer.provider}
        onClose={() => (showFileManager = false)}
      />{/if}

    {#if showUploadForPrint}<FileUploadModal
        folderId={null}
        onClose={() => (showUploadForPrint = false)}
        onUploadComplete={() => {}}
        autoUpload
        accept={printableArtifactAccept(capabilities)}
        validateFile={(file) => {
          if (!isPrintableArtifact(file.name, capabilities)) {
            return unsupportedArtifactMessage;
          }
        }}
        onFileUploaded={(uploadedFile) => {
          const slicedFor = (uploadedFile.metadata as Record<string, unknown>)?.sliced_for_model as
            string | undefined;
          const printerModel = mapModelCode(printer.model);
          if (slicedFor && printerModel && slicedFor.toLowerCase() !== printerModel.toLowerCase()) {
            api.deleteLibraryFile(uploadedFile.id).catch(() => {});
            return $t(
              'printers.incompatibleFile',
              'This file was sliced for {{slicedFor}}, but this printer is a {{printerModel}}',
              {
                slicedFor,
                printerModel,
              },
            );
          }
          printAfterUpload = {
            id: uploadedFile.id,
            filename: uploadedFile.filename,
          };
        }}
      />{/if}

    {#if printAfterUpload}
      {#await import('../dispatch/PrintModal.svelte')}
        <div role="status">{$t('common.loading')}</div>
      {:then dialog}
        <dialog.default
          mode="create"
          libraryFileId={printAfterUpload.id}
          archiveName={printAfterUpload.filename}
          initialSelectedPrinterIds={[printer.id]}
          onClose={() => (printAfterUpload = null)}
          onSuccess={() => (printAfterUpload = null)}
          cleanupLibraryAfterDispatch
        />
      {:catch error}
        <ConfirmModal
          title={$t('common.error')}
          message={String(error)}
          onCancel={() => (printAfterUpload = null)}
          onConfirm={() => (printAfterUpload = null)}
        />
      {/await}
    {/if}

    {#if isBambu && showMQTTDebug}<MQTTDebugModal
        printerId={printer.id}
        printerName={printer.name}
        onClose={() => (showMQTTDebug = false)}
      />{/if}

    {#if isBambu && showDiagnostic}<ConnectionDiagnosticModal
        printerId={printer.id}
        printerName={printer.name}
        onClose={() => (showDiagnostic = false)}
      />{/if}

    {#if showPrinterInfo}<PrinterInfoModal
        {printer}
        {status}
        totalPrintHours={maintenanceInfo?.total_print_hours}
        onClose={closePrinterInfo}
      />{/if}

    {#if plateCheckResult}<div
        class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
        use:backdrop={() => closePlateCheckModal()}
      >
        <div
          class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-w-lg w-full"
        >
          <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
            <div class="flex items-center gap-2">
              {#if plateCheckResult.needs_calibration}<ScanSearch
                  class="w-5 h-5 text-blue-500"
                />{:else}{#if plateCheckResult.is_empty}<CheckCircle
                    class="w-5 h-5 text-green-500"
                  />{:else}<XCircle class="w-5 h-5 text-yellow-500" />{/if}{/if}
              <h2 class="text-lg font-semibold text-white">Build Plate Check</h2>
              {#if plateCheckResult.reference_count !== undefined && plateCheckResult.max_references}<span
                  class="text-xs text-bambu-gray bg-bambu-dark-tertiary px-2 py-1 rounded"
                >
                  {plateCheckResult.reference_count}/{plateCheckResult.max_references} refs
                </span>{/if}
            </div>
            <button
              onclick={() => closePlateCheckModal()}
              class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
            >
              <X class="w-5 h-5" />
            </button>
          </div>
          <div class="p-4 space-y-4">
            {#if plateCheckResult.needs_calibration}
              <div
                class="p-3 rounded-lg bg-blue-100 dark:bg-blue-500/20 border border-blue-300 dark:border-blue-500/50"
              >
                <p class="font-medium text-blue-700 dark:text-blue-400">
                  {$t('printers.plateDetection.calibrationRequired')}
                </p>
                <p class="text-sm text-bambu-gray mt-1">
                  {@html $t('printers.plateDetection.calibrationInstructions')}
                </p>
              </div>
              <div class="text-sm text-bambu-gray space-y-2">
                <p>{$t('printers.plateDetection.calibrationDescription')}</p>
                <p>{@html $t('printers.plateDetection.calibrationTip')}</p>
              </div>
            {:else}
              <div
                class={`p-3 rounded-lg ${plateCheckResult.is_empty ? 'bg-green-100 dark:bg-green-500/20 border border-green-300 dark:border-green-500/50' : 'bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-300 dark:border-yellow-500/50'}`}
              >
                <p
                  class={`font-medium ${plateCheckResult.is_empty ? 'text-green-700 dark:text-green-400' : 'text-yellow-700 dark:text-yellow-400'}`}
                >
                  {plateCheckResult.is_empty
                    ? $t('printers.plateDetection.plateEmpty')
                    : $t('printers.plateDetection.objectsDetected')}
                </p>
                <p class="text-sm text-bambu-gray mt-1">
                  {$t('printers.plateDetection.confidence')}: {Math.round(plateCheckResult.confidence * 100)}%
                  | {$t('printers.plateDetection.difference')}: {plateCheckResult.difference_percent.toFixed(
                    1,
                  )}%
                </p>
              </div>
              {#if plateCheckResult.debug_image_url}<div>
                  <p class="text-sm text-bambu-gray mb-2">{$t('printers.plateDetection.analysisPreview')}</p>
                  <img
                    src={plateCheckResult.debug_image_url}
                    alt={$t('printers.plateDetection.analysisPreview')}
                    class="w-full rounded-lg border border-bambu-dark-tertiary"
                  />
                  <p class="text-xs text-bambu-gray mt-2">
                    {$t('printers.plateDetection.analysisLegend')}
                  </p>
                </div>{/if}
              <p class="text-xs text-bambu-gray">
                {plateCheckResult.message}
              </p>
            {/if}

            {#if plateReferences && plateReferences.references.length > 0}<div class="mt-4">
                <div class="flex items-center gap-2 mb-2">
                  <p class="text-sm font-medium text-white shrink-0">
                    {$t('printers.plateDetection.savedReferences', {
                      count: plateReferences.references.length,
                      max: plateReferences.max_references,
                    })}
                  </p>
                  <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
                </div>
                <div class="grid grid-cols-5 gap-2">
                  {#each plateReferences.references as ref (ref.index)}
                    <div class="relative group">
                      <img
                        src={api.getPlateReferenceThumbnailUrl(printer.id, ref.index)}
                        alt={ref.label || `Reference ${ref.index + 1}`}
                        class="w-full aspect-video object-cover rounded border border-bambu-dark-tertiary"
                      />

                      <button
                        onclick={() => handleDeleteRef(ref.index)}
                        class="absolute top-1 right-1 p-0.5 bg-red-500/80 rounded opacity-0 group-hover:opacity-100 transition-opacity"
                        title={$t('printers.plateDetection.deleteReference')}
                      >
                        <X class="w-3 h-3 text-white" />
                      </button>

                      {#if editingRefLabel?.index === ref.index}<input
                          type="text"
                          value={editingRefLabel.label}
                          oninput={(e) =>
                            editingRefLabel &&
                            (editingRefLabel = {
                              ...editingRefLabel,
                              label: e.currentTarget.value,
                            })}
                          onblur={() =>
                            editingRefLabel && handleUpdateRefLabel(ref.index, editingRefLabel.label)}
                          onkeydown={(e) => {
                            if (e.key === 'Enter')
                              editingRefLabel && handleUpdateRefLabel(ref.index, editingRefLabel.label);
                            if (e.key === 'Escape') editingRefLabel = null;
                          }}
                          class="w-full mt-1 px-1 py-0.5 text-xs bg-bambu-dark-tertiary border border-bambu-green rounded text-white"
                          {@attach (element) => {
                            element.focus();
                          }}
                          placeholder={$t('printers.plateDetection.labelPlaceholder')}
                        />{:else}<button
                          type="button"
                          class="text-xs text-bambu-gray mt-1 truncate cursor-pointer hover:text-white"
                          onclick={() =>
                            (editingRefLabel = {
                              index: ref.index,
                              label: ref.label,
                            })}
                          title={ref.label
                            ? $t('printers.plateDetection.clickToEdit', {
                                label: ref.label,
                              })
                            : $t('printers.plateDetection.clickToAddLabel')}
                        >
                          {#if ref.label}{ref.label}{:else}<span class="italic opacity-50">
                              {$t('printers.noLabel')}
                            </span>{/if}
                        </button>{/if}

                      <p class="text-[10px] text-bambu-gray/60">
                        {ref.timestamp ? (parseUTCDate(ref.timestamp)?.toLocaleDateString() ?? '') : ''}
                      </p>
                    </div>
                  {/each}
                </div>
              </div>{/if}

            {#if !plateCheckResult.needs_calibration}<div class="mt-4">
                <div class="flex items-center justify-between mb-2">
                  <div class="flex min-w-0 flex-1 items-center gap-2">
                    <p class="text-sm font-medium text-white shrink-0">{$t('printers.roi.title')}</p>
                    <div class="flex-1 h-[2px] bg-bambu-dark-tertiary"></div>
                  </div>
                  {#if !editingRoi}<Button
                      variant="ghost"
                      size="sm"
                      onclick={() =>
                        (editingRoi = plateCheckResult?.roi || {
                          x: 0.15,
                          y: 0.35,
                          w: 0.7,
                          h: 0.55,
                        })}
                    >
                      <Pencil class="w-3 h-3 mr-1" />
                      {$t('common.edit')}
                    </Button>{:else}<div class="flex gap-1">
                      <Button
                        variant="ghost"
                        size="sm"
                        onclick={() => (editingRoi = null)}
                        disabled={isSavingRoi}
                      >
                        {$t('common.cancel')}
                      </Button>
                      <Button size="sm" onclick={handleSaveRoi} disabled={isSavingRoi}>
                        {#if isSavingRoi}<Loader2 class="w-3 h-3 animate-spin" />{:else}{$t(
                            'common.save',
                          )}{/if}
                      </Button>
                    </div>{/if}
                </div>
                {#if editingRoi}<div class="space-y-3 bg-bambu-dark-tertiary/50 p-3 rounded-lg">
                    <div class="grid grid-cols-2 gap-3">
                      <div>
                        <label for={fieldId + '-field-1'} class="text-xs text-bambu-gray">
                          {$t('printers.roi.xStart')}
                        </label>
                        <input
                          id={fieldId + '-field-1'}
                          type="range"
                          min="0"
                          max="0.9"
                          step="0.01"
                          value={editingRoi.x}
                          oninput={(e) =>
                            editingRoi &&
                            (editingRoi = {
                              ...editingRoi,
                              x: parseFloat(e.currentTarget.value),
                            })}
                          class="w-full h-1.5 bg-bambu-dark-tertiary rounded-lg cursor-pointer accent-green-500"
                        />
                        <span class="text-xs text-bambu-gray">{Math.round(editingRoi.x * 100)}%</span>
                      </div>
                      <div>
                        <label for={fieldId + '-field-2'} class="text-xs text-bambu-gray">
                          {$t('printers.roi.yStart')}
                        </label>
                        <input
                          id={fieldId + '-field-2'}
                          type="range"
                          min="0"
                          max="0.9"
                          step="0.01"
                          value={editingRoi.y}
                          oninput={(e) =>
                            editingRoi &&
                            (editingRoi = {
                              ...editingRoi,
                              y: parseFloat(e.currentTarget.value),
                            })}
                          class="w-full h-1.5 bg-bambu-dark-tertiary rounded-lg cursor-pointer accent-green-500"
                        />
                        <span class="text-xs text-bambu-gray">{Math.round(editingRoi.y * 100)}%</span>
                      </div>
                      <div>
                        <label for={fieldId + '-field-3'} class="text-xs text-bambu-gray">
                          {$t('printers.width')}
                        </label>
                        <input
                          id={fieldId + '-field-3'}
                          type="range"
                          min="0.1"
                          max="1"
                          step="0.01"
                          value={editingRoi.w}
                          oninput={(e) =>
                            editingRoi &&
                            (editingRoi = {
                              ...editingRoi,
                              w: parseFloat(e.currentTarget.value),
                            })}
                          class="w-full h-1.5 bg-bambu-dark-tertiary rounded-lg cursor-pointer accent-green-500"
                        />
                        <span class="text-xs text-bambu-gray">{Math.round(editingRoi.w * 100)}%</span>
                      </div>
                      <div>
                        <label for={fieldId + '-field-4'} class="text-xs text-bambu-gray">
                          {$t('printers.height')}
                        </label>
                        <input
                          id={fieldId + '-field-4'}
                          type="range"
                          min="0.1"
                          max="1"
                          step="0.01"
                          value={editingRoi.h}
                          oninput={(e) =>
                            editingRoi &&
                            (editingRoi = {
                              ...editingRoi,
                              h: parseFloat(e.currentTarget.value),
                            })}
                          class="w-full h-1.5 bg-bambu-dark-tertiary rounded-lg cursor-pointer accent-green-500"
                        />
                        <span class="text-xs text-bambu-gray">{Math.round(editingRoi.h * 100)}%</span>
                      </div>
                    </div>
                    <p class="text-xs text-bambu-gray">
                      {$t('printers.roi.instruction')}
                    </p>
                  </div>{:else}<p class="text-xs text-bambu-gray">
                    Current: X={Math.round((plateCheckResult.roi?.x || 0.15) * 100)}%, Y={Math.round(
                      (plateCheckResult.roi?.y || 0.35) * 100,
                    )}%, W={Math.round((plateCheckResult.roi?.w || 0.7) * 100)}%, H={Math.round(
                      (plateCheckResult.roi?.h || 0.55) * 100,
                    )}%
                  </p>{/if}
              </div>{/if}
          </div>
          <div class="flex justify-end gap-2 p-4">
            {#if plateCheckResult.needs_calibration}
              <Button variant="ghost" onclick={() => closePlateCheckModal()}>
                {$t('common.cancel')}
              </Button>
              <Button onclick={() => handleCalibratePlate()} disabled={isCalibrating}>
                {#if isCalibrating}
                  <Loader2 class="w-4 h-4 mr-2 animate-spin" />
                  Calibrating...
                {:else}{'Calibrate Empty Plate'}{/if}
              </Button>
            {:else}
              <Button variant="ghost" onclick={() => handleCalibratePlate()} disabled={isCalibrating}>
                {isCalibrating
                  ? 'Adding...'
                  : `Add Reference (${plateReferences?.references.length || 0}/${plateReferences?.max_references || 5})`}
              </Button>
              <Button onclick={() => closePlateCheckModal()}>Close</Button>
            {/if}
          </div>
        </div>
      </div>{/if}

    {#if showPowerOnConfirm && smartPlug}<ConfirmModal
        title={$t('printers.confirm.powerOnTitle')}
        message={$t('printers.confirm.powerOnMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.confirm.powerOnButton')}
        variant="default"
        onConfirm={() => {
          powerControlMutation.mutate('on');
          showPowerOnConfirm = false;
        }}
        onCancel={() => (showPowerOnConfirm = false)}
      />{/if}

    {#if confirmMaintenanceEnter}<ConfirmModal
        title={$t('printers.maintenance.confirmMidPrintTitle')}
        message={$t('printers.maintenance.confirmMidPrintMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.maintenance.menuEnter')}
        variant="danger"
        onConfirm={() => {
          maintenanceMutation.mutate(false);
          confirmMaintenanceEnter = false;
        }}
        onCancel={() => (confirmMaintenanceEnter = false)}
      />{/if}

    {#if showPowerOffConfirm && smartPlug}<ConfirmModal
        title={$t('printers.confirm.powerOffTitle')}
        message={isPrintingOrPaused
          ? $t('printers.confirm.powerOffWarning', {
              name: printer.name,
            })
          : $t('printers.confirm.powerOffMessage', {
              name: printer.name,
            })}
        confirmText={$t('printers.confirm.powerOffButton')}
        variant="danger"
        onConfirm={() => {
          powerControlMutation.mutate('off');
          showPowerOffConfirm = false;
        }}
        onCancel={() => (showPowerOffConfirm = false)}
      />{/if}

    {#if haToggleConfirm}<ConfirmModal
        title={$t('printers.confirm.haToggleTitle', {
          name: haToggleConfirm.name,
        })}
        message={isPrintingOrPaused
          ? $t('printers.confirm.haToggleWarning', {
              name: printer.name,
              entity: haToggleConfirm.ha_entity_id || haToggleConfirm.name,
            })
          : $t('printers.confirm.haToggleMessage', {
              entity: haToggleConfirm.ha_entity_id || haToggleConfirm.name,
            })}
        confirmText={$t('printers.confirm.haToggleButton')}
        variant={isPrintingOrPaused ? 'danger' : 'default'}
        onConfirm={() => {
          if (haToggleConfirm)
            runScriptMutation.mutate({
              id: haToggleConfirm.id,
              action: 'toggle',
            });
          haToggleConfirm = null;
        }}
        onCancel={() => (haToggleConfirm = null)}
      />{/if}

    {#if showStopConfirm}<ConfirmModal
        title={$t('printers.confirm.stopTitle')}
        message={$t('printers.confirm.stopMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.confirm.stopButton')}
        variant="danger"
        onConfirm={() => {
          stopPrintMutation.mutate();
          showStopConfirm = false;
        }}
        onCancel={() => (showStopConfirm = false)}
      />{/if}

    {#if showEmergencyStopConfirm}<ConfirmModal
        title={$t('printers.emergencyStopTitle')}
        message={$t('printers.emergencyStopMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.emergencyStopConfirm')}
        variant="danger"
        onConfirm={() => {
          emergencyStopMutation.mutate();
          showEmergencyStopConfirm = false;
        }}
        onCancel={() => (showEmergencyStopConfirm = false)}
      />{/if}

    {#if showPauseConfirm}<ConfirmModal
        title={$t('printers.confirm.pauseTitle')}
        message={$t('printers.confirm.pauseMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.confirm.pauseButton')}
        variant="default"
        onConfirm={() => {
          pausePrintMutation.mutate();
          showPauseConfirm = false;
        }}
        onCancel={() => (showPauseConfirm = false)}
      />{/if}

    {#if showResumeConfirm}<ConfirmModal
        title={$t('printers.confirm.resumeTitle')}
        message={$t('printers.confirm.resumeMessage', {
          name: printer.name,
        })}
        confirmText={$t('printers.confirm.resumeButton')}
        variant="default"
        onConfirm={() => {
          resumePrintMutation.mutate();
          showResumeConfirm = false;
        }}
        onCancel={() => (showResumeConfirm = false)}
      />{/if}

    {#if showNotHomedModal}<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
        <div
          class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl w-full max-w-sm p-5"
        >
          <div class="flex items-start gap-3 mb-4">
            <AlertTriangle class="w-5 h-5 text-yellow-600 dark:text-yellow-400 flex-shrink-0 mt-0.5" />
            <div>
              <h3 class="text-sm font-semibold text-white mb-1">
                {$t('printers.bedJog.notHomedTitle')}
              </h3>
              <p class="text-xs text-bambu-gray leading-relaxed">
                {$t('printers.bedJog.notHomedMessage')}
              </p>
            </div>
          </div>
          <div class="flex flex-col gap-2">
            <button
              onclick={() => {
                homeAxesMutation.mutate('all');
                showNotHomedModal = null;
              }}
              class="w-full px-3 py-2 rounded-lg text-xs font-medium bg-bambu-green/20 text-bambu-green hover:bg-bambu-green/30 transition-colors"
            >
              {$t('printers.bedJog.homeZ')}
            </button>
            <button
              onclick={() => {
                if (!showNotHomedModal) return;
                const d = showNotHomedModal.distance;
                try {
                  sessionStorage.setItem(`bambuddy.bedJog.warned.${printer.id}`, '1');
                } catch {}
                bedJogMutation.mutate({
                  distance: d,
                  force: true,
                });
                showNotHomedModal = null;
              }}
              class="w-full px-3 py-2 rounded-lg text-xs font-medium bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 hover:bg-yellow-500/30 transition-colors"
            >
              {$t('printers.bedJog.moveAnyway')}
            </button>
            <button
              onclick={() => (showNotHomedModal = null)}
              class="w-full px-3 py-2 rounded-lg text-xs font-medium bg-bambu-dark text-bambu-gray hover:bg-bambu-dark-tertiary transition-colors"
            >
              {$t('common.cancel')}
            </button>
          </div>
        </div>
      </div>{/if}

    {#if isBambu && capabilities.object_cancellation}<SkipObjectsModal
        printerId={printer.id}
        isOpen={showSkipObjectsModal}
        onClose={() => (showSkipObjectsModal = false)}
      />{/if}

    {#if isBambu && showHMSModal}<HMSErrorModal
        printerName={printer.name}
        errors={status?.hms_errors || []}
        onClose={() => (showHMSModal = false)}
        printerId={printer.id}
        {hasPermission}
      />{/if}

    {#if isBambu && capabilities.ams && amsBackupModalOpen && status}<AmsBackupModal
        isOpen={amsBackupModalOpen}
        state={status.ams_filament_backup}
        amsUnits={status.ams}
        amsExtruderMap={status.ams_extruder_map}
        isDualNozzle={printer.nozzle_count === 2 || status?.temperatures?.nozzle_2 !== undefined}
        canToggle={hasPermission('printers:control')}
        pending={setAmsBackupMutation.isPending}
        onToggle={(next) => setAmsBackupMutation.mutate(next)}
        onClose={() => (amsBackupModalOpen = false)}
      />{/if}

    {#if isBambu && capabilities.ams && amsHistoryModal}<AMSHistoryModal
        isOpen={!!amsHistoryModal}
        onClose={() => (amsHistoryModal = null)}
        printerId={printer.id}
        printerName={printer.name}
        amsId={amsHistoryModal.amsId}
        amsLabel={amsHistoryModal.amsLabel}
        initialMode={amsHistoryModal.mode}
        thresholds={amsThresholds}
      />{/if}

    {#if heaterHistoryModal}<HeaterHistoryModal
        isOpen={!!heaterHistoryModal}
        onClose={() => (heaterHistoryModal = null)}
        printerId={printer.id}
        printerName={printer.name}
        initialKind={heaterHistoryModal.initialKind}
        availableKinds={heaterHistoryModal.availableKinds}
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

    {#if assignSpoolModal}<AssignSpoolModal
        isOpen={!!assignSpoolModal}
        onClose={() => (assignSpoolModal = null)}
        printerId={assignSpoolModal.printerId}
        amsId={assignSpoolModal.amsId}
        trayId={assignSpoolModal.trayId}
        trayInfo={assignSpoolModal.trayInfo}
        spoolmanEnabled={!!spoolmanEnabled}
      />{/if}

    {#if isBambu && capabilities.ams && configureSlotModal}<ConfigureAmsSlotModal
        isOpen={!!configureSlotModal}
        onClose={() => (configureSlotModal = null)}
        printerId={printer.id}
        slotInfo={configureSlotModal}
        printerModel={mapModelCode(printer.model) || undefined}
        onSuccess={() => {
          queryClient.invalidateQueries({
            queryKey: ['slotPresets', printer.id],
          });
          queryClient.invalidateQueries({
            queryKey: queryKeys.printerStatus(printer.id),
          });
        }}
      />{/if}

    {#if showEditModal}<EditPrinterModal {printer} onClose={() => (showEditModal = false)} />{/if}

    {#if isBambu && capabilities.firmware_information && showFirmwareModal && firmwareInfo}<FirmwareUpdateModal
        {printer}
        {firmwareInfo}
        onClose={() => (showFirmwareModal = false)}
      />{/if}

    {#if dryingPopoverAmsId !== null && dryingPopoverPos}{#snippet dryingOptions()}
        {#if !!dryingPopoverPos}{@const maxTemp = maxDryingTemperature(dryingPopoverModuleType)}
          {@const sliderMin = 35}
          {@const sliderMax = maxTemp + 10}

          <div class="fixed inset-0 z-[100]" use:backdrop={() => (dryingPopoverAmsId = null)}></div>

          <div
            class="fixed z-[101] flex flex-col w-[240px] bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl overflow-hidden"
            style={inlineStyles({
              top: dryingPopoverPos.top,
              left: dryingPopoverPos.left,
              maxHeight: `calc(100dvh - ${dryingPopoverPos.top}px - 8px)`,
            })}
          >
            <div class="shrink-0 flex items-center justify-center gap-2 px-3 py-2.5">
              <Flame class="w-3.5 h-3.5 text-bambu-green" />
              <span class="text-sm text-white font-medium text-center">{$t('printers.drying.start')}</span>
            </div>
            <div class="shrink-0 h-px bg-bambu-dark-tertiary"></div>

            <div class="px-3 py-2.5 space-y-2.5 overflow-y-auto min-h-0">
              <div>
                <label for={fieldId + '-field-5'} class="text-[10px] text-white/70 font-medium mb-1 block">
                  {$t('printers.filaments')}
                </label>
                <ToolbarDropdown
                  id={fieldId + '-field-5'}
                  value={dryingFilament}
                  options={Object.keys(dryingPresets).map((fil) => ({
                    value: fil,
                    label: fil,
                  }))}
                  onChange={(fil) => {
                    dryingFilament = fil;
                    const preset = dryingPresets[fil];
                    if (preset) {
                      const key = dryingPopoverModuleType === 'n3s' ? 'n3s' : 'n3f';
                      dryingTemp = preset[key];
                      dryingDuration =
                        dryingPopoverModuleType === 'n3s' ? preset.n3s_hours : preset.n3f_hours;
                    }
                  }}
                  fullWidth
                />
              </div>

              <div>
                <div class="flex items-center justify-between mb-1">
                  <label for={fieldId + '-field-6'} class="text-[10px] text-white/70 font-medium">
                    {$t('printers.drying.temperature')}
                  </label>
                  <div class="flex items-center gap-1">
                    <input
                      id={fieldId + '-field-6'}
                      type="number"
                      min={45}
                      max={maxTemp}
                      value={dryingTemp}
                      oninput={(e) =>
                        (dryingTemp = clampDryingTemperature(Number(e.currentTarget.value) || 45, dryingPopoverModuleType))}
                      class="w-12 px-1 py-0.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-[11px] text-center focus:outline-none focus:border-bambu-green [appearance:textfield] [&amp;::-webkit-outer-spin-button]:appearance-none [&amp;::-webkit-inner-spin-button]:appearance-none"
                    />
                    <span class="text-[10px] text-bambu-gray">°C</span>
                  </div>
                </div>
                <input
                  aria-label={$t('printers.drying.temperature')}
                  type="range"
                  min={sliderMin}
                  max={sliderMax}
                  value={dryingTemp}
                  oninput={(e) =>
                    (dryingTemp = clampDryingTemperature(Number(e.currentTarget.value), dryingPopoverModuleType))}
                  class="w-full h-1 accent-bambu-green cursor-pointer"
                />
                <div class="flex justify-between text-[9px] text-bambu-gray/50 mt-0.5">
                  <span>45°C</span>
                  <span>{maxTemp}°C</span>
                </div>
              </div>

              <div>
                <div class="flex items-center justify-between mb-1">
                  <label for={fieldId + '-field-7'} class="text-[10px] text-white/70 font-medium">
                    {$t('printers.drying.duration')}
                  </label>
                  <div class="flex items-center gap-1">
                    <input
                      id={fieldId + '-field-7'}
                      type="number"
                      min={1}
                      max={24}
                      value={dryingDuration}
                      oninput={(e) =>
                        (dryingDuration = Math.min(24, Math.max(1, Number(e.currentTarget.value) || 1)))}
                      class="w-10 px-1 py-0.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-[11px] text-center focus:outline-none focus:border-bambu-green [appearance:textfield] [&amp;::-webkit-outer-spin-button]:appearance-none [&amp;::-webkit-inner-spin-button]:appearance-none"
                    />
                    <span class="text-[10px] text-bambu-gray">{$t('printers.drying.hours')}</span>
                  </div>
                </div>
                <input
                  aria-label={$t('printers.drying.duration')}
                  type="range"
                  min={1}
                  max={24}
                  value={dryingDuration}
                  oninput={(e) => (dryingDuration = Number(e.currentTarget.value))}
                  class="w-full h-1 accent-bambu-green cursor-pointer"
                />
                <div class="flex justify-between text-[9px] text-bambu-gray/50 mt-0.5">
                  <span>1h</span>
                  <span>24h</span>
                </div>
              </div>

              {#snippet rotationOptions()}
                {@const trayLoadedInThisAms = isTrayLoadedInThisAms(amsData, dryingPopoverAmsId)}
                {@const rotateChecked = dryingRotateTray && !trayLoadedInThisAms}
                <button
                  type="button"
                  onclick={() => (dryingRotateTray = !dryingRotateTray)}
                  aria-pressed={rotateChecked}
                  disabled={trayLoadedInThisAms}
                  title={trayLoadedInThisAms ? $t('printers.drying.rotateUnavailableReason') : undefined}
                  class={`h-8 w-full rounded-lg border px-2 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${rotateChecked ? 'bg-bambu-green border-bambu-green text-white' : 'bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary disabled:hover:bg-bambu-dark'}`}
                >
                  {$t('printers.drying.rotateTray')}
                </button>{/snippet}{@render rotationOptions()}
            </div>
            <div class="shrink-0 h-px bg-bambu-dark-tertiary"></div>

            <div class="shrink-0 px-3 pt-2.5 pb-3">
              <button
                onclick={() => {
                  if (dryingPopoverAmsId !== null) {
                    const trayLoadedInThisAms = isTrayLoadedInThisAms(amsData, dryingPopoverAmsId);
                    startDryingMutation.mutate({
                      amsId: dryingPopoverAmsId,
                      temp: dryingTemp,
                      duration: dryingDuration,
                      filament: dryingFilament,
                      rotateTray: dryingRotateTray && !trayLoadedInThisAms,
                    });
                  }
                }}
                disabled={startDryingMutation.isPending}
                class="w-full py-1.5 bg-bambu-green hover:bg-bambu-green/80 text-white text-xs font-medium rounded-lg transition-colors disabled:opacity-50"
              >
                {startDryingMutation.isPending
                  ? $t('printers.drying.startingDrying')
                  : $t('printers.drying.start')}
              </button>
            </div>
          </div>
        {/if}{/snippet}{@render dryingOptions()}{/if}
  </Card>{/if}
