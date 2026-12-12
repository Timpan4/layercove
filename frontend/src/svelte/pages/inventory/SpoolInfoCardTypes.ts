import { type MatchedSpool } from './kiosk.svelte';

// Storage key for default core weight
export const DEFAULT_CORE_WEIGHT_KEY = 'spoolbuddy-default-core-weight';

export function getDefaultCoreWeight(): number {
  try {
    const stored = localStorage.getItem(DEFAULT_CORE_WEIGHT_KEY);
    if (stored) {
      const weight = parseInt(stored, 10);
      if (weight >= 0 && weight <= 500) return weight;
    }
  } catch {
    // Ignore errors
  }
  return 250; // Default 250g (typical Bambu spool core)
}

export interface SpoolInfoCardProps {
  spool: MatchedSpool;
  scaleWeight: number | null;
  onClose?: () => void;
  onSyncWeight?: () => void;
  onAssignToAms?: () => void;
  isAssigned?: boolean;
  onUnassignFromAms?: () => void;
}

export interface UnknownTagCardProps {
  tagUid: string;
  scaleWeight: number | null;
  coreWeight?: number;
  onLinkSpool?: () => void;
  onAddToInventory?: () => void;
  onClose?: () => void;
}
