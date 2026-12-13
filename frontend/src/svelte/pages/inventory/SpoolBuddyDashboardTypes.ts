export function normalizeHexTag(value: string | null | undefined): string {
  if (!value) return '';
  return value.replace(/[^0-9a-f]/gi, '').toUpperCase();
}

export function tagsEquivalent(a: string | null | undefined, b: string | null | undefined): boolean {
  const aNorm = normalizeHexTag(a);
  const bNorm = normalizeHexTag(b);
  if (!aNorm || !bNorm) return false;
  if (aNorm === bNorm) return true;
  // Some readers report shortened UID forms.
  return aNorm.endsWith(bNorm) || bNorm.endsWith(aNorm);
}

// Color palette for the cycling spool animation
export const SPOOL_COLORS = [
  '#00AE42',
  '#FF6B35',
  '#3B82F6',
  '#EF4444',
  '#A855F7',
  '#FBBF24',
  '#14B8A6',
  '#EC4899',
  '#F97316',
  '#22C55E',
];
