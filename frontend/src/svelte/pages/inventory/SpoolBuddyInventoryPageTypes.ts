import { type InventorySpool } from '../../../api/client';
import { spoolColorString } from '../../../utils/colors';
import { formatSlotLabel } from '../../../utils/amsHelpers';

export type SlotInfo = { ams_id: number; tray_id: number; printer_name?: string | null };

export type FilterMode = 'all' | 'in_ams' | string;

// string = material name

export function spoolColor(spool: InventorySpool): string {
  return spoolColorString(spool.rgba);
}

export function spoolRemaining(spool: InventorySpool): number {
  return Math.max(0, spool.label_weight - spool.weight_used);
}

export function spoolPct(spool: InventorySpool): number {
  if (spool.label_weight <= 0) return 0;
  return Math.max(0, Math.min(100, ((spool.label_weight - spool.weight_used) / spool.label_weight) * 100));
}

export function spoolDisplayName(spool: InventorySpool): string {
  const parts = [spool.material];
  if (spool.subtype) parts.push(spool.subtype);
  return parts.join(' ');
}

export function assignmentLabel(a: SlotInfo): string {
  const isExternal = a.ams_id === 254 || a.ams_id === 255;
  const isHt = !isExternal && a.ams_id >= 128;
  return formatSlotLabel(a.ams_id, a.tray_id, isHt, isExternal);
}
