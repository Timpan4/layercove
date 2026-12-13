import type { FilamentReqsData } from './types';
import { getColorName } from '../../../utils/colors';
import {
  normalizeColor,
  effectivePreferLowest,
  filamentTypesCompatible,
  normalizeColorForCompare,
  colorsAreSimilar,
  formatSlotLabel,
  getGlobalTrayId,
  preferLowestSortKey,
  compareSortKeys,
} from '../../../utils/amsHelpers';
import type { PrinterStatus, SpoolAssignment } from '../../../api/client';

/**
 * Build loaded filaments list from printer status.
 * Extracts filaments from all AMS units (regular and HT) and external spool.
 */
export function buildLoadedFilaments(printerStatus: PrinterStatus | undefined): LoadedFilament[] {
  const filaments: LoadedFilament[] = [];
  const amsExtruderMap = printerStatus?.ams_extruder_map;
  // Dual-nozzle detection. The backend always emits a 2-entry nozzles array
  // (default-stub second entry for single-nozzle printers), so length is not
  // a reliable signal. Real second-nozzle hardware sets `nozzle_diameter` from
  // the MQTT `right_nozzle_diameter` field; without
  // that field, nozzles[1] stays at its empty default. Belt-and-braces: a
  // populated ams_extruder_map (dual-nozzle with AMS) and >1 vt_tray (only
  // dual-nozzle hardware exposes multiple external feeds) each independently
  // imply dual-nozzle — keep them as fallbacks for any firmware rev that
  // surfaces one signal but not the other. (#1257)
  const hasDualNozzle =
    Boolean(printerStatus?.nozzles?.[1]?.nozzle_diameter)
    || (amsExtruderMap && Object.keys(amsExtruderMap).length > 0)
    || (printerStatus?.vt_tray?.length ?? 0) > 1;

  // Add filaments from all AMS units (regular and HT)
  printerStatus?.ams?.forEach((amsUnit) => {
    const isHt = amsUnit.tray.length === 1; // AMS-HT has single tray
    amsUnit.tray.forEach((tray) => {
      if (tray.tray_type) {
        const color = normalizeColor(tray.tray_color);
        filaments.push({
          type: tray.tray_type,
          color,
          colorName: getColorName(color),
          amsId: amsUnit.id,
          trayId: tray.id,
          isHt,
          isExternal: false,
          label: formatSlotLabel(amsUnit.id, tray.id, isHt, false),
          globalTrayId: getGlobalTrayId(amsUnit.id, tray.id, false),
          trayInfoIdx: tray.tray_info_idx || '',
          traySubBrands: tray.tray_sub_brands || '',
          extruderId: amsExtruderMap?.[String(amsUnit.id)],
          remain: tray.remain ?? -1,
        });
      }
    });
  });

  // Add external spool(s) if loaded
  for (const extTray of printerStatus?.vt_tray ?? []) {
    if (extTray.tray_type) {
      const color = normalizeColor(extTray.tray_color);
      const trayId = extTray.id ?? 254;
      const hasDualExternal = (printerStatus?.vt_tray?.length ?? 0) > 1;
      filaments.push({
        type: extTray.tray_type,
        color,
        colorName: getColorName(color),
        amsId: -1,
        trayId: trayId - 254,
        isHt: false,
        isExternal: true,
        label: hasDualExternal ? (trayId === 254 ? 'Ext-L' : 'Ext-R') : 'External',
        globalTrayId: trayId,
        trayInfoIdx: extTray.tray_info_idx || '',
        traySubBrands: extTray.tray_sub_brands || '',
        extruderId: hasDualNozzle ? (255 - trayId) : undefined,
        remain: extTray.remain ?? -1,
      });
    }
  }

  return filaments;
}

export interface LoadedFilament {
  type: string;
  color: string;
  colorName: string;
  amsId: number;
  trayId: number;
  isHt: boolean;
  isExternal: boolean;
  label: string;
  globalTrayId: number;
  /** Unique spool identifier (e.g., "GFA00", "P4d64437") */
  trayInfoIdx?: string;
  /** Filament subtype name (e.g., "PLA Basic", "PLA Matte", "PETG HF") */
  traySubBrands?: string;
  /** Extruder ID for dual-nozzle printers (0=right, 1=left) */
  extruderId?: number;
  /** Remaining filament percentage (0-100), -1 = unknown */
  remain: number;
}

export type ManualMappings = Record<number, number>;
export type Slot = FilamentReqsData['filaments'][number];
export type PrinterMapping = ReturnType<typeof mapFilaments>;

export function assignmentMap(assignments: SpoolAssignment[] | undefined, printerId: number) {
  const result = new Map<number, SpoolAssignment>();
  for (const assignment of assignments ?? []) {
    if (assignment.printer_id === printerId) {
      result.set(getGlobalTrayId(assignment.ams_id, assignment.tray_id, assignment.ams_id === 255), assignment);
    }
  }
  return result;
}

function byColor(req: Slot, available: LoadedFilament[]) {
  const matching = available.filter(f => filamentTypesCompatible(f.type, req.type));
  return matching.find(f => normalizeColorForCompare(f.color) === normalizeColorForCompare(req.color))
    ?? matching.find(f => colorsAreSimilar(f.color, req.color))
    ?? matching[0];
}

// Preview, material checks and queue writes all use this exact per-printer result.
export function mapFilaments(
  requirements: FilamentReqsData | undefined, status: PrinterStatus | undefined,
  manual: ManualMappings, preferLowest?: boolean, inventory?: Map<number, number>,
) {
  const loaded = buildLoadedFilaments(status);
  const used = new Set(Object.values(manual));
  const sorted = effectivePreferLowest(preferLowest, status?.ams_filament_backup)
    ? [...loaded].sort((a, b) => compareSortKeys(preferLowestSortKey(a, inventory), preferLowestSortKey(b, inventory)))
    : loaded;
  const rows = (requirements?.filaments ?? []).map(req => {
    const override = loaded.find(f => f.globalTrayId === manual[req.slot_id]);
    // Explicit overrides may cross extruders. Automatic assignments may only
    // do that on a printer fitted with a filament track switch.
    const available = sorted.filter(f => !used.has(f.globalTrayId)
      && (status?.fila_switch?.installed || req.nozzle_id == null || req.nozzle_id === f.extruderId));
    const sku = req.tray_info_idx ? available.filter(f => f.trayInfoIdx === req.tray_info_idx) : [];
    const unique = !override && sku.length === 1;
    const match = override ?? (unique ? sku[0] : byColor(req, sku) ?? byColor(req, available));
    if (match) used.add(match.globalTrayId);
    const typeMatch = unique || (match && filamentTypesCompatible(match.type, req.type));
    const colorMatch = unique || (match && (normalizeColorForCompare(match.color) === normalizeColorForCompare(req.color)
      || colorsAreSimilar(match.color, req.color)));
    return {
      ...req, loaded: match, isManual: Boolean(override),
      status: !typeMatch ? 'mismatch' : colorMatch ? 'match' : 'type_only',
    };
  });

  // Preserve gaps in the 1-based source slots. Tray zero is a valid assignment.
  const length = rows.reduce((max, row) => Math.max(max, row.slot_id || 0), 0);
  const mapping = length && loaded.length ? new Array<number>(length).fill(-1) : undefined;
  if (mapping) {
    for (const row of rows) {
      if (row.slot_id > 0) mapping[row.slot_id - 1] = row.loaded?.globalTrayId ?? -1;
    }
  }
  return { rows, loaded, mapping, status };
}
