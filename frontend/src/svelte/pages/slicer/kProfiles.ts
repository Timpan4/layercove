import { type KProfile, type Permission } from '../../../api/client';

export function formatK(value: unknown): string | null {
  if (typeof value !== 'number' && typeof value !== 'string') return null;
  if (typeof value === 'string' && !/^(?:\d+\.?\d*|\.\d+)$/.test(value.trim())) return null;
  const number = Number(value);
  return Number.isFinite(number) && number >= 0 ? number.toFixed(6) : null;
}

export interface KProfileCardProps {
  profile: KProfile;
  onEdit: () => void;
  onCopy?: () => void;
  selectionMode?: boolean;
  isSelected?: boolean;
  onToggleSelect?: () => void;
  note?: string; // Note text to display as preview
}
// Truncate to 3 decimal places (like Bambu Studio) instead of rounding
export const truncateK = (value: string) => {
  const num = parseFloat(value);
  return (Math.trunc(num * 1000) / 1000).toFixed(3);
};
// Get flow type label from nozzle_id (e.g., "HH00-0.4" -> "HF", "HS00-0.4" -> "S")
export const getFlowTypeLabel = (nozzleId: string) => {
  if (nozzleId.startsWith('HH')) return 'HF'; // High Flow
  return 'S'; // Standard Flow (default)
};
// Extract nozzle type prefix from nozzle_id (e.g., "HH00-0.4" -> "HH00")
export const getNozzleTypePrefix = (nozzleId: string) => {
  const match = nozzleId.match(/^([A-Z]{2}\d{2})/);
  return match ? match[1] : 'HH00';
};
// Extract filament name from profile name (e.g., "High Flow_Devil Design PLA Basic" -> "Devil Design PLA Basic")
export const extractFilamentName = (profileName: string) => {
  // Profile names are formatted as "{Flow Type}_{Filament Name}" or "{Flow Type} {Filament Name}"
  // Remove common prefixes - check both underscore and space separators
  const prefixes = [
    'High Flow_',
    'High Flow ', // underscore or space
    'Standard_',
    'Standard ',
    'HF_',
    'HF ',
    'S_',
    'S ',
  ];
  for (const prefix of prefixes) {
    if (profileName.startsWith(prefix)) {
      return profileName.slice(prefix.length);
    }
  }
  // If no prefix found, check for underscore separator
  const underscoreIdx = profileName.indexOf('_');
  if (underscoreIdx > 0) {
    return profileName.slice(underscoreIdx + 1);
  }
  return profileName;
};

export interface KProfileModalProps {
  profile?: KProfile;
  copyFrom?: KProfile;
  printerId: number;
  nozzleDiameter: string;
  existingProfiles?: KProfile[]; // Existing profiles for filament selection
  builtinFilaments?: { filament_id: string; name: string }[]; // Filament ID → name lookup
  isDualNozzle?: boolean; // Whether this is a dual-nozzle printer
  initialNote?: string; // Initial note value for the profile
  initialNoteKey?: string | null; // Key the note was stored under (for clearing)
  onClose: () => void;
  onSave: () => void;
  onSaveNote?: (settingId: string, note: string) => void; // Callback to save note
  hasPermission: (permission: Permission) => boolean;
}

export type ExtruderFilter = 'all' | 'left' | 'right';

export type FlowTypeFilter = 'all' | 'hf' | 's';

export type SortOption = 'name' | 'k_value' | 'filament';
// localStorage keys
export const STORAGE_KEYS = {
  NOZZLE_DIAMETER: 'bambusy_kprofiles_nozzle',
  SORT_OPTION: 'bambusy_kprofiles_sort',
};
