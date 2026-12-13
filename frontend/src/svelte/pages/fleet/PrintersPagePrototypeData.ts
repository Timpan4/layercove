import type { AMSTray, Printer, PrinterStatus } from '../../../api/client';
import { filterKnownHMSErrors } from './HMSErrorModalData';
export type SortOption = 'name' | 'status' | 'model' | 'location' | 'eta';
export type PrototypeVariant = 'a' | 'b' | 'c' | 'd';
export type PrinterState = 'printing' | 'paused' | 'finished' | 'idle' | 'offline' | 'problem';
type DisplayTray = Pick<AMSTray, 'id' | 'tray_color' | 'tray_type' | 'tray_sub_brands' | 'remain'>;
type DisplayStatus = Pick<PrinterStatus,
  'connected' | 'state' | 'progress' | 'remaining_time' | 'layer_num' | 'total_layers' |
  'current_print' | 'subtask_name' | 'current_plate_id' | 'gcode_file' | 'stg_cur_name' |
  'temperatures' | 'firmware_version' | 'wifi_signal' | 'wired_network' | 'door_open' |
  'awaiting_plate_clear' | 'hms_errors'
> & { ams: { id: number; tray: DisplayTray[] }[]; vt_tray: DisplayTray[] };
export interface PrototypePrinter {
  printer: Pick<Printer, 'id' | 'name' | 'provider' | 'model' | 'location' | 'camera_rotation'> & {
    capabilities: Pick<Printer['capabilities'], 'camera'>;
  };
  status?: DisplayStatus;
}
export interface PrintersPagePrototypeProps {
  printers: PrototypePrinter[];
  totalPrinters: number;
  isLoading: boolean;
  search: string;
  statusFilter: string;
  locationFilter: string;
  availableLocations: string[];
  hideOffline: boolean;
  sortBy: SortOption;
  canAdd: boolean;
  onSearchChange: (value: string) => void;
  onStatusFilterChange: (value: string) => void;
  onLocationFilterChange: (value: string) => void;
  onHideOfflineChange: () => void;
  onSortChange: (value: SortOption) => void;
  onAddPrinter?: () => void;
  onOpenControls?: (printerId: number) => void;
  initialSelectedPrinterId?: number | null;
  production?: boolean;
}
export const variants: Array<{
  key: PrototypeVariant;
  name: string;
}> = [
  {
    key: 'a',
    name: 'Command Drawer',
  },
  {
    key: 'b',
    name: 'Inline Deck',
  },
  {
    key: 'c',
    name: 'Focus Banner',
  },
  {
    key: 'd',
    name: 'Command Deck',
  },
];
export const stateMeta: Record<
  PrinterState,
  {
    label: string;
    dot: string;
    chip: string;
  }
> = {
  printing: {
    label: 'Printing',
    dot: 'bg-bambu-green',
    chip: 'border-bambu-green/30 bg-bambu-green/10 text-bambu-gray dark:text-bambu-green',
  },
  paused: {
    label: 'Paused',
    dot: 'bg-amber-400',
    chip: 'border-amber-400/30 bg-amber-400/10 text-bambu-gray dark:text-amber-300',
  },
  finished: {
    label: 'Finished',
    dot: 'bg-blue-400',
    chip: 'border-blue-400/30 bg-blue-400/10 text-bambu-gray dark:text-blue-300',
  },
  idle: {
    label: 'Ready',
    dot: 'bg-emerald-400',
    chip: 'border-emerald-400/30 bg-emerald-400/10 text-bambu-gray dark:text-emerald-300',
  },
  offline: {
    label: 'Offline',
    dot: 'bg-zinc-500',
    chip: 'border-white/10 bg-white/5 text-bambu-gray dark:text-zinc-400',
  },
  problem: {
    label: 'Needs attention',
    dot: 'bg-red-400',
    chip: 'border-red-400/30 bg-red-400/10 text-bambu-gray dark:text-red-300',
  },
};
export function getState(status?: DisplayStatus, supportsHms = true): PrinterState {
  if (!status?.connected) return 'offline';
  if (supportsHms && status.hms_errors && filterKnownHMSErrors(status.hms_errors).length) return 'problem';
  const state = status.state?.toLowerCase() ?? '';
  if (state.includes('pause')) return 'paused';
  if (state === 'running' || state.includes('print') || state.includes('prepare')) return 'printing';
  if (state.includes('finish') || state.includes('complete') || state.includes('fail')) return 'finished';
  return 'idle';
}
export function formatTime(minutes: number | null | undefined): string {
  if (!minutes || minutes <= 0) return 'Ready now';
  const hours = Math.floor(minutes / 60);
  const remaining = Math.round(minutes % 60);
  return hours ? `${hours}h ${remaining}m left` : `${remaining}m left`;
}
