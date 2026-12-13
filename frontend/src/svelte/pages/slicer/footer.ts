export interface SlicerFooterProps {
  status?: string;
  plateName: string;
  objectCount: number | null;
  engine?: { label: string; hash: string };
  shortcutHint?: string;
}
