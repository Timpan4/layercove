// Known material types for name-parsing fallback
export const MATERIAL_TYPES = [
  'PLA',
  'PETG',
  'PCTG',
  'ABS',
  'ASA',
  'TPU',
  'PC',
  'PA',
  'PVA',
  'HIPS',
  'PP',
  'PET',
  'NYLON',
];

export const FILAMENT_TYPE_COLORS: Record<string, string> = {
  PLA: 'E8E8E8',
  PETG: '4A90D9',
  ABS: 'E67E22',
  ASA: 'D35400',
  TPU: '9B59B6',
  PC: 'BDC3C7',
  PA: '2ECC71',
  NYLON: '2ECC71',
  PVA: 'F1C40F',
  HIPS: '95A5A6',
  PP: 'ECF0F1',
  PET: '3498DB',
};
// Extract material type from preset name as fallback
export function parseMaterialFromName(name: string): string | null {
  const upper = name.toUpperCase();
  for (const mat of MATERIAL_TYPES) {
    if (new RegExp(`\\b${mat}\\b`).test(upper)) return mat;
  }
  return null;
}
// Extract vendor from preset name (text before the material type)
export function parseVendorFromName(name: string): string | null {
  // Strip printer/nozzle suffix first (e.g. "@BBL X1C")
  const clean = name.replace(/@.+$/, '').trim();
  const upper = clean.toUpperCase();
  for (const mat of MATERIAL_TYPES) {
    const idx = upper.indexOf(mat);
    if (idx > 0) {
      const vendor = clean.slice(0, idx).trim();
      // Skip if vendor looks like a generic prefix (e.g., "Generic", "Bambu")
      if (vendor && vendor.length > 1) return vendor;
    }
  }
  return null;
}
