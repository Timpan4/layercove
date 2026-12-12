import { type AMSUnit, type AMSTray } from '../../../api/client';

export function trayColorToCSS(color: string | null): string {
  if (!color) return '#808080';
  return `#${color.slice(0, 6)}`;
}

export function isTrayEmpty(tray: AMSTray): boolean {
  return !tray.tray_type || tray.tray_type === '';
}

// Mirror of PrintersPage.getEmptySlotKind (#1694): 'physical' when firmware
// confirms no spool (state 9/10), 'reset' when tray_type is absent but the
// firmware hasn't confirmed empty (= spool loaded, slot just unconfigured).
export function getEmptySlotKind(tray: AMSTray): 'physical' | 'reset' | null {
  if (tray.tray_type) return null;
  const state = (tray as { state?: number | null }).state ?? null;
  return state === 9 || state === 10 ? 'physical' : 'reset';
}

export function getAmsName(id: number): string {
  if (id <= 3) return `AMS ${String.fromCharCode(65 + id)}`;
  if (id >= 128 && id <= 135) return `AMS HT ${String.fromCharCode(65 + id - 128)}`;
  return `AMS ${id}`;
}

// --- Components ---

export interface SpoolSlotProps {
  tray: AMSTray;
  slotIndex: number;
  isActive: boolean;
  fillOverride?: number | null;
  spoolmanFill?: number | null;
  onClick?: () => void;
}

export interface AmsThresholds {
  humidityGood: number;
  humidityFair: number;
  tempGood: number;
  tempFair: number;
}

export interface AmsUnitCardProps {
  unit: AMSUnit;
  activeSlot: number | null;
  onConfigureSlot?: (amsId: number, trayId: number, tray: AMSTray | null) => void;
  isDualNozzle?: boolean;
  nozzleSide?: 'L' | 'R' | null;
  thresholds?: AmsThresholds;
  fillOverrides?: Record<string, number>;
  spoolmanFillOverrides?: Record<string, number>;
}
