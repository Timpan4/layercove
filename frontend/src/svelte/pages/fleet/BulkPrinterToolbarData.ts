import { type Printer, type HMSError } from '../../../api/client';
export type BulkAction = 'stop' | 'pause' | 'resume' | 'clearPlate' | 'clearHMS';
export type PrinterState = 'printing' | 'paused' | 'finished' | 'idle' | 'error' | 'offline';
export interface PrinterStatus {
  connected: boolean;
  state: string | null;
  hms_errors?: HMSError[];
  awaiting_plate_clear?: boolean;
}
export interface BulkPrinterToolbarProps {
  selectedIds: Set<number>;
  printers: Printer[];
  onClose: () => void;
  onSelectAll: () => void;
  onSelectByLocation: (location: string) => void;
  onSelectByState: (state: PrinterState) => void;
  onAction: (action: BulkAction) => void;
  actionPending: boolean;
}
export const STATE_OPTIONS: {
  key: PrinterState;
  dot: string;
}[] = [
  {
    key: 'printing',
    dot: 'bg-bambu-green',
  },
  {
    key: 'paused',
    dot: 'bg-status-warning',
  },
  {
    key: 'finished',
    dot: 'bg-blue-400',
  },
  {
    key: 'idle',
    dot: 'bg-bambu-green',
  },
  {
    key: 'error',
    dot: 'bg-status-error',
  },
  {
    key: 'offline',
    dot: 'bg-gray-400',
  },
];
