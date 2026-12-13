import { type AmsUnitLike } from '../../../utils/amsHelpers';
export interface AmsBackupModalProps {
  isOpen: boolean;
  state: boolean | null;
  amsUnits: AmsUnitLike[] | undefined;
  amsExtruderMap: Record<string, number> | undefined;
  isDualNozzle: boolean;
  canToggle: boolean;
  pending: boolean;
  onToggle: (next: boolean) => void;
  onClose: () => void;
}
export function formatSlotLabel(amsId: number, slotIdx: number, totalTraysOnUnit: number): string {
  const isHt = totalTraysOnUnit === 1 || amsId >= 128;
  const normalizedId = amsId >= 128 ? amsId - 128 : amsId;
  const letter = String.fromCharCode(65 + normalizedId);
  return isHt ? `HT·${slotIdx + 1}` : `${letter}·${slotIdx + 1}`;
}
export function pickContrastTextColor(rgbaHex: string | null | undefined): string {
  const s = (rgbaHex || '').replace('#', '').slice(0, 6);
  if (s.length !== 6) return '#FFFFFF';
  const r = parseInt(s.slice(0, 2), 16);
  const g = parseInt(s.slice(2, 4), 16);
  const b = parseInt(s.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return '#FFFFFF';
  const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
  return luma > 0.55 ? '#1A1A1A' : '#FFFFFF';
}
