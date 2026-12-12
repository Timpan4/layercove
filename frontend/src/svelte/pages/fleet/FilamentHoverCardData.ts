import { type Snippet } from 'svelte';
export interface FilamentData {
  vendor: 'Bambu Lab' | 'Generic';
  profile: string;
  colorName: string;
  colorHex: string | null;
  kFactor: string;
  fillLevel: number | null;
  trayUuid?: string | null;
  tagUid?: string | null;
  fillSource?: 'ams' | 'spoolman' | 'inventory';
}
export interface SpoolmanConfig {
  enabled: boolean;
  onLinkSpool?: () => void;
  onUnlinkSpool?: () => void;
  linkedSpoolId?: number | null;
  spoolmanUrl?: string | null;
  syncMode?: string | null;
}
export interface InventoryConfig {
  onAssignSpool?: () => void;
  onUnassignSpool?: () => void;
  assignedSpool?: {
    id: number;
    material: string;
    brand: string | null;
    color_name: string | null;
    remainingWeightGrams?: number | null;
  } | null;
  isAssigned?: boolean;
}
export interface ConfigureSlotConfig {
  enabled: boolean;
  onConfigure?: () => void;
}
export interface FilamentHoverCardProps {
  data: FilamentData;
  children: Snippet;
  disabled?: boolean;
  className?: string;
  spoolman?: SpoolmanConfig;
  inventory?: InventoryConfig;
  configureSlot?: ConfigureSlotConfig;
  actions?: Snippet;
}
export interface EmptySlotHoverCardProps {
  children: Snippet;
  className?: string;
  configureSlot?: ConfigureSlotConfig;
  onAssignSpool?: () => void;
  actions?: Snippet;
  kind?: 'physical' | 'reset';
}
