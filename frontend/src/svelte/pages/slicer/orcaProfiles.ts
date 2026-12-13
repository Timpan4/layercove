import { type TFunction } from 'i18next';
import { type OrcaProfileListResponse, type OrcaProfileMeta } from '../../../api/client';
import { type Snippet } from 'svelte';
/**
 * Read-only profile browser for the Orca Cloud tab.
 *
 * Visual parity with Bambu Cloud's CloudProfilesView: same filter bar layout,
 * same 3-column grouped list (Filament / Process / Printer), same card
 * styling. Differences vs the Bambu version are removals — no
 * Create / Edit / Duplicate / Delete / Compare / Templates buttons because
 * Orca's `/sync/push` and `/sync/delete` endpoints aren't wired in this
 * shipping cut (planned for a follow-up). The "Owner" filter is also
 * dropped: every profile that lives in a user's Orca Cloud account is
 * user-authored, the system/builtin distinction doesn't apply.
 */
export type ProfileType = 'all' | 'filament' | 'printer' | 'process';

export interface PresetMeta {
  printer: string | null;
  nozzle: string | null;
  layerHeight: string | null;
  filamentType: string | null;
}
// Orca inherits BambuStudio names like "Bambu PLA Basic @BBL X1C".
export function extractMetadata(name: string): PresetMeta {
  const printerMatch = name.match(
    /@?\s*(?:BBL\s+)?(?:Bambu\s+Lab\s+)?([XPAH][1-9][A-Z]?(?:\s*(?:Carbon|mini))?|H2D)/i,
  );
  const nozzlePattern = /(\d+\.?\d*)\s*(?:mm\s*)?nozzle|nozzle\s*(\d+\.?\d*)/i;
  const nozzleMatch = name.match(nozzlePattern);
  const layerMatch = name.replace(nozzlePattern, '').match(/(\d+\.?\d*)\s*mm/i);
  const filamentMatch = name.match(
    /\b(PETG|ABS|ASA|TPU|PC|PVA|HIPS|PP|PET(?:-?CF)?|PA(?:-?CF)?|PLA(?:-?CF)?)\b/i,
  );
  return {
    printer: printerMatch ? printerMatch[1].trim() : null,
    nozzle: nozzleMatch ? (nozzleMatch[1] || nozzleMatch[2]) + 'mm' : null,
    layerHeight: layerMatch ? layerMatch[1] + 'mm' : null,
    filamentType: filamentMatch ? filamentMatch[1].toUpperCase() : null,
  };
}

export interface OrcaCloudProfilesViewProps {
  scope: readonly (string | number | null)[];
  settings: OrcaProfileListResponse;
  lastSyncTime?: Date;
  onRefresh: () => void;
  isRefreshing: boolean;
  t: TFunction;
}

export interface PresetColumnProps {
  icon: Snippet;
  title: string;
  presets: (OrcaProfileMeta & { meta: PresetMeta })[];
  emptyText: string;
  onSelect: (preset: OrcaProfileMeta) => void;
}

export interface OrcaPresetDetailModalProps {
  scope: OrcaCloudProfilesViewProps['scope'];
  setting: OrcaProfileMeta;
  onClose: () => void;
  t: TFunction;
}
