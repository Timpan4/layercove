import { type InventorySpool } from '../../../api/client';

export type Tab = 'existing' | 'new' | 'replace';

export type WriteStatus = 'idle' | 'selected' | 'writing' | 'success' | 'error';

export const SIMPLE_COMMON_MATERIALS = ['PLA', 'PETG', 'ABS', 'ASA', 'TPU', 'PA', 'PC', 'PVA', 'HIPS'];

export function isReplaceTagged(spool: InventorySpool): boolean {
  return !!(spool.tag_uid || spool.tray_uuid);
}

export type NewSpoolSubTab = 'filament' | 'pa-profile';

export type NewSpoolViewMode = 'simple' | 'full';
