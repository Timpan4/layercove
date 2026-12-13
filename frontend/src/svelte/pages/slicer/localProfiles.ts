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
const materialToken = new RegExp(`\\b(?:${MATERIAL_TYPES.join('|')})\\b`, 'i');

export function parseMaterialFromName(name: string): string | null {
  return name.match(materialToken)?.[0].toUpperCase() ?? null;
}

export function parseVendorFromName(name: string): string | null {
  const clean = name.replace(/@.+$/, '').trim();
  const index = clean.search(materialToken);
  if (index <= 0) return null;
  const vendor = clean.slice(0, index).trim();
  return vendor.length > 1 ? vendor : null;
}
