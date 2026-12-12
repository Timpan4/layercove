import { NOZZLE_TEMP_DEFAULTS, buildPresetOptions } from '../../../utils/temperatureFanPresets';
import { normalizePrintState } from '../../../utils/printerState';
import { type Printer, type HMSError } from '../../../api/client';
import { type PrinterState } from './BulkPrinterToolbarData';
import { filterKnownHMSErrors } from './HMSErrorModalData';
export const DRYING_POPOVER_WIDTH = 240;
export const DRYING_POPOVER_ESTIMATED_HEIGHT = 320;
export interface SpoolmanSlotAssignmentRow {
  printer_id: number;
  ams_id: number;
  tray_id: number;
  spoolman_spool_id: number;
}
export function formatKValue(k: number | null | undefined): string {
  const value = k ?? 0.02;
  return value.toFixed(3);
}
export function nozzleTypeName(type: string, t: (key: string) => string): string {
  if (!type) return '';
  if (type.includes('hardened')) return t('printers.nozzleHardenedSteel');
  if (type.includes('stainless')) return t('printers.nozzleStainlessSteel');
  if (type.includes('tungsten')) return t('printers.nozzleTungstenCarbide');
  if (type.length >= 4) {
    const material = type.slice(2, 4);
    if (material === '00') return t('printers.nozzleStainlessSteel');
    if (material === '01') return t('printers.nozzleHardenedSteel');
    if (material === '05') return t('printers.nozzleTungstenCarbide');
  }
  if (type === '00') return t('printers.nozzleStainlessSteel');
  if (type === '01') return t('printers.nozzleHardenedSteel');
  if (type === '05') return t('printers.nozzleTungstenCarbide');
  if (type.startsWith('H')) return t('printers.nozzleHardenedSteel');
  return type;
}
export function nozzleFlowName(type: string, t: (key: string) => string): string {
  if (!type) return '';
  if (type.startsWith('HH')) return t('printers.nozzleHighFlow');
  if (type.startsWith('HS')) return t('printers.nozzleStandardFlow');
  return '';
}
export interface HeaterThermometerProps {
  className?: string;
  color: string;
  isHeating: boolean;
}
export interface AmsBackupBadgeProps {
  state: boolean | null;
  onClick: () => void;
}
export interface HumidityIndicatorProps {
  humidity: number | string;
  goodThreshold?: number;
  fairThreshold?: number;
  onClick?: () => void;
  compact?: boolean;
}
export interface TemperatureIndicatorProps {
  temp: number;
  goodThreshold?: number;
  fairThreshold?: number;
  onClick?: () => void;
  compact?: boolean;
}
export function getEmptySlotKind(
  tray:
    | {
        tray_type?: string | null;
        state?: number | null;
      }
    | null
    | undefined,
): 'physical' | 'reset' | null {
  if (tray?.tray_type) return null;
  return tray?.state === 9 || tray?.state === 10 ? 'physical' : 'reset';
}
export interface PrinterMaintenanceInfo {
  due_count: number;
  warning_count: number;
  total_print_hours: number;
}
export type SortOption = 'name' | 'status' | 'model' | 'location' | 'eta';
export type ViewMode = 'expanded' | 'compact';
export type ToolbarDropdownOption<T extends string> = {
  value: T;
  label: string;
};
export const NOZZLE_TEMPERATURE_OPTIONS = buildPresetOptions(NOZZLE_TEMP_DEFAULTS, 'C');
export const STATUS_GROUP_ORDER: string[] = ['error', 'printing', 'paused', 'finished', 'idle', 'offline'];
export const STATUS_GROUP_META: Record<
  string,
  {
    labelKey: string;
    dot: string;
  }
> = {
  error: {
    labelKey: 'printers.status.problem',
    dot: 'bg-status-error',
  },
  printing: {
    labelKey: 'printers.status.printing',
    dot: 'bg-bambu-green animate-pulse',
  },
  paused: {
    labelKey: 'printers.status.paused',
    dot: 'bg-status-warning',
  },
  finished: {
    labelKey: 'printers.status.finished',
    dot: 'bg-blue-400',
  },
  idle: {
    labelKey: 'printers.status.idle',
    dot: 'bg-bambu-green',
  },
  offline: {
    labelKey: 'printers.status.offline',
    dot: 'bg-gray-400',
  },
};
export function isPrintableArtifact(
  filename: string,
  capabilities: Pick<Printer['capabilities'], 'upload_gcode' | 'upload_3mf'>,
): boolean {
  const lower = filename.toLowerCase();
  if (lower.endsWith('.3mf')) return lower.includes('.gcode.') && capabilities.upload_3mf;
  if (lower.endsWith('.gcode')) return capabilities.upload_gcode;
  return false;
}
export function printableArtifactAccept(
  capabilities: Pick<Printer['capabilities'], 'upload_gcode' | 'upload_3mf'>,
): string {
  return [capabilities.upload_gcode && '.gcode', capabilities.upload_3mf && '.3mf'].filter(Boolean).join(',');
}
export function classifyPrinterStatus(
  status:
    | {
        connected: boolean;
        state: string | null;
        hms_errors?: HMSError[];
      }
    | undefined,
  supportsHms = true,
): PrinterState {
  if (!status?.connected) return 'offline';
  const hmsErrors = supportsHms && status.hms_errors ? filterKnownHMSErrors(status.hms_errors) : [];
  if (hmsErrors.length > 0) return 'error';
  switch (normalizePrintState(status.state)) {
    case 'preparing':
      return 'printing';
    case 'printing':
      return 'printing';
    case 'paused':
      return 'paused';
    case 'finished':
      return 'finished';
    case 'failed':
      return 'finished';
    default:
      return 'idle';
  }
}
export function getStatusDisplay(
  state: string | null | undefined,
  stg_cur_name: string | null | undefined,
): string {
  if (stg_cur_name) {
    return stg_cur_name;
  }
  switch (normalizePrintState(state)) {
    case 'preparing':
      return 'Preparing';
    case 'printing':
      return 'Printing';
    case 'paused':
      return 'Paused';
    case 'finished':
      return 'Finished';
    case 'failed':
      return 'Failed';
    case 'idle':
      return state && state.toUpperCase() !== 'IDLE'
        ? state.charAt(0) + state.slice(1).toLowerCase()
        : 'Idle';
  }
}
export const MODELS_WITH_CHAMBER_FAN: ReadonlySet<string> = new Set([
  'X1C',
  'X1',
  'X1E',
  'X2D',
  'P1S',
  'P2S',
  'H2D',
  'H2D Pro',
  'H2C',
  'H2S',
]);
export function mapModelCode(ssdpModel: string | null): string {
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
export function isDryingModule(moduleType: string): moduleType is 'n3f' | 'n3s' {
  return moduleType === 'n3f' || moduleType === 'n3s';
}

export function formatDryTime(minutes: number) {
  return minutes >= 60 ? `${Math.floor(minutes / 60)}h ${minutes % 60}m` : `${minutes}m`;
}

export function maxDryingTemperature(moduleType: string) {
  return moduleType === 'n3s' ? 85 : 65;
}

export function clampDryingTemperature(value: number, moduleType: string) {
  return Math.min(maxDryingTemperature(moduleType), Math.max(45, value));
}

export function dryingDefaults(moduleType: string, filament: string, presets: typeof DRYING_PRESETS) {
  const preset = presets[filament] ?? presets.PLA;
  return {
    temp: moduleType === 'n3s' ? preset.n3s || preset.n3f : preset.n3f,
    duration: moduleType === 'n3s' ? preset.n3s_hours : preset.n3f_hours,
    rotateTray: false,
  };
}

export function isTrayLoadedInThisAms(
  units: { id: number; tray?: { state?: number | null }[] }[], id: number | null,
) {
  return units.find(unit => unit.id === id)?.tray?.some(tray => tray.state === 11) ?? false;
}

export const DRYING_PRESETS: Record<
  string,
  {
    n3f: number;
    n3s: number;
    n3f_hours: number;
    n3s_hours: number;
  }
> = {
  PLA: {
    n3f: 45,
    n3s: 45,
    n3f_hours: 12,
    n3s_hours: 12,
  },
  PETG: {
    n3f: 65,
    n3s: 65,
    n3f_hours: 12,
    n3s_hours: 12,
  },
  TPU: {
    n3f: 65,
    n3s: 75,
    n3f_hours: 12,
    n3s_hours: 18,
  },
  ABS: {
    n3f: 65,
    n3s: 80,
    n3f_hours: 12,
    n3s_hours: 8,
  },
  ASA: {
    n3f: 65,
    n3s: 80,
    n3f_hours: 12,
    n3s_hours: 8,
  },
  PA: {
    n3f: 65,
    n3s: 85,
    n3f_hours: 12,
    n3s_hours: 12,
  },
  PC: {
    n3f: 65,
    n3s: 80,
    n3f_hours: 12,
    n3s_hours: 8,
  },
  PVA: {
    n3f: 65,
    n3s: 85,
    n3f_hours: 12,
    n3s_hours: 18,
  },
};
