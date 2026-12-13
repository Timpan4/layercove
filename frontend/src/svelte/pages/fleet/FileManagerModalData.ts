import { Folder, File, Film, FileBox, FileText, Image } from '@lucide/svelte';
export interface FileManagerModalProps {
  printerId: number;
  printerName: string;
  provider?: 'bambu' | 'moonraker';
  onClose: () => void;
}
export type PrinterViewerTab = '3d' | 'gcode';
export interface PrinterFileViewerModalProps {
  printerId: number;
  filePath: string;
  filename: string;
  onClose: () => void;
}
export function formatStorageSize(bytes: number): string {
  if (bytes === 0) return '0 GB';
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) {
    return `${gb.toFixed(1)} GB`;
  }
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(0)} MB`;
}
export function getFileIcon(filename: string, isDirectory: boolean) {
  if (isDirectory) return Folder;
  const ext = filename.toLowerCase().split('.').pop() || '';
  switch (ext) {
    case '3mf':
      return FileBox;
    case 'gcode':
      return FileText;
    case 'mp4':
    case 'avi':
      return Film;
    case 'png':
    case 'jpg':
    case 'jpeg':
      return Image;
    default:
      return File;
  }
}
export type SortOption = 'name-asc' | 'name-desc' | 'size-asc' | 'size-desc' | 'date-asc' | 'date-desc';
export const SORT_OPTIONS: {
  value: SortOption;
  label: string;
}[] = [
  {
    value: 'name-asc',
    label: 'Name (A-Z)',
  },
  {
    value: 'name-desc',
    label: 'Name (Z-A)',
  },
  {
    value: 'size-asc',
    label: 'Size (smallest)',
  },
  {
    value: 'size-desc',
    label: 'Size (largest)',
  },
  {
    value: 'date-asc',
    label: 'Date (oldest)',
  },
  {
    value: 'date-desc',
    label: 'Date (newest)',
  },
];
