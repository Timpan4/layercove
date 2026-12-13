import type { api, InventorySpool, LinkedSpoolInfo, Printer, PrinterStatus, PrintQueueItem, SpoolAssignment } from '../../../../api/client';
import { getAmsLabel, getFallbackSpoolTag, getGlobalTrayId } from '../../../../utils/amsHelpers';

export type FleetPrinter = {
  printer: Printer;
  status?: PrinterStatus;
  state: 'printing' | 'paused' | 'error' | 'idle' | 'finished' | 'failed' | 'offline';
};

// Older servers only advertise the camera capability when a stream URL is present.
export function snapshotOnly(printer: Printer) {
  return printer.provider === 'moonraker' && !!printer.external_camera_enabled &&
    !!(printer.external_camera_url || printer.external_camera_snapshot_url) &&
    (printer.external_camera_type === 'snapshot' || (!printer.external_camera_url && !!printer.external_camera_snapshot_url));
}

export interface Inventory {
  assignments?: SpoolAssignment[];
  spools?: InventorySpool[];
  slots?: Awaited<ReturnType<typeof api.getSpoolmanSlotAssignments>>;
  linked?: Record<string, LinkedSpoolInfo>;
}

export const fieldNames = [
  'finish', 'nozzle', 'bed', 'chamber', 'filament', 'source', 'speed',
  'layerHeight', 'nozzleSize', 'plate', 'location', 'network', 'next',
] as const;
export type Field = typeof fieldNames[number];
export const defaults: Field[] = ['finish', 'nozzle', 'bed', 'chamber', 'filament'];

export function savedFields() {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem('printerOverviewFields') ?? 'null');
    const chosen = fieldNames.filter(field => Array.isArray(saved) && saved.includes(field));
    if (chosen.length) return chosen;
  } catch { /* An unreadable preference should not block the dashboard. */ }
  return defaults;
}

export function jobTitle(job: PrintQueueItem) {
  return job.archive_name || job.library_file_name || `#${job.id}`;
}

export function colorCode(color?: string | null) {
  const match = color?.match(/^#?([a-f0-9]{6})(?:[a-f0-9]{2})?$/i);
  return match ? '#' + match[1] : undefined;
}

// Use the active physical slot, never the first populated tray of a multi-spool unit.
export function activeSpool({ printer, status }: FleetPrinter, inventory: Inventory) {
  if (!status?.connected) return;
  const active = status.tray_now;
  const external = status.vt_tray ?? [];
  const unit = active < 254
    ? status.ams?.find(ams => ams.tray.some(tray => getGlobalTrayId(ams.id, tray.id, false) === active))
    : undefined;
  const right = active === 254 && printer.nozzle_count === 2 && status.active_extruder === 0;
  const tray = unit
    ? unit.tray.find(t => getGlobalTrayId(unit.id, t.id, false) === active)
    : active === 254 ? external.find(t => t.id === (right ? 255 : 254))
    : !status.ams?.length && external.length === 1 && active == null ? external[0] : undefined;
  const amsId = unit?.id ?? 255;
  const slot = unit ? tray?.id : right ? 1 : 0;
  if (slot == null || (!unit && !tray && active !== 254 && printer.provider !== 'moonraker')) return;
  const matches = (a: { printer_id: number; ams_id: number; tray_id: number }) =>
    a.printer_id === printer.id && a.ams_id === amsId && a.tray_id === slot;
  const assigned = inventory.slots?.find(matches);
  const config = printer.moonraker_config;
  const spoolId = printer.provider === 'moonraker' && config?.spoolman_accounting_owner === 'layercove'
    ? config.spoolman_spool_id : assigned?.spoolman_spool_id;
  const spool = inventory.spools?.find(s => s.id === spoolId) ?? inventory.assignments?.find(matches)?.spool;
  const tag = tray?.tray_uuid || tray?.tag_uid || (printer.serial_number && getFallbackSpoolTag(printer.serial_number, amsId, slot));
  const linked = tag ? inventory.linked?.[tag.toUpperCase()] : undefined;
  const material = tray?.tray_type || spool?.material;
  if (!material) return;
  const weight = linked?.filament_weight ?? spool?.label_weight;
  const remaining = linked?.remaining_weight ?? (spool && spool.label_weight > 0 && spool.weight_used != null
    ? spool.label_weight - spool.weight_used : null);
  const grams = remaining != null && Number.isFinite(remaining) ? Math.max(0, Math.round(remaining)) : null;
  const percent = grams != null && weight && weight > 0 ? Math.min(100, Math.round(grams / weight * 100))
    : tray && tray.remain != null && tray.remain >= 0 && tray.remain <= 100 ? Math.round(tray.remain) : null;
  return { material, grams, percent, color: colorCode(tray?.tray_color || spool?.rgba),
    source: unit ? `${getAmsLabel(unit.id, unit.tray.length)} · ${slot + 1}` : null };
}
export interface OverviewProps {
  printers: FleetPrinter[];
  counts: Record<FleetPrinter['state'], number>;
  totalPrinters: number;
  isLoading: boolean;
  search: string;
  statusFilter: string;
  locationFilter: string;
  availableLocations: string[];
  hideOffline: boolean;
  sortBy: SortOption;
  ascending: boolean;
  canAdd: boolean;
  onSearchChange: (value: string) => void;
  onStatusFilterChange: (value: string) => void;
  onLocationFilterChange: (value: string) => void;
  onHideOfflineChange: () => void;
  onSortChange: (value: SortOption) => void;
  onReverse: () => void;
  onAddPrinter: () => void;
  initialSelectedPrinterId: number | null;
  onOpenControls: (printerId: number) => void;
  inventory: Inventory;
  timeFormat: TimeFormat;
  maxLive: number;
  snapshotMs: number;
}

import type { TimeFormat } from '../../../../utils/date';
import type { SortOption } from '../PrintersPageData';
import type { TFunction } from 'i18next';

export interface Cursor { time: number | null; move: (time: number | null) => void }
export function fieldLabels(t: TFunction): Record<Field, string> {
  return {
    finish: t('overview.finish', 'Finish'), chamber: t('printers.temperatures.chamber'),
    nozzle: t('printers.temperatures.nozzle'), bed: t('printers.temperatures.bed'),
    filament: t('overview.filament', 'Filament'), source: t('overview.source', 'Source'),
    speed: t('overview.speed', 'Speed'), layerHeight: t('overview.layerHeight', 'Layer height'),
    nozzleSize: t('overview.nozzleSize', 'Nozzle size'), plate: t('overview.plate', 'Plate'),
    location: t('overview.location', 'Location'), network: t('overview.network', 'Network'),
    next: t('overview.next', 'Next job'),
  };
}
