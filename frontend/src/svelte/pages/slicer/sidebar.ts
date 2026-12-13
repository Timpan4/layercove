import { type Snippet } from 'svelte';

export type SettingsMode = 'simple' | 'advanced' | 'expert';

export type SettingsScope = 'global' | 'object';

export type SlicerSetting = {
  key: string;
  label: string;
  description?: string;
  mode: SettingsMode;
  scope: SettingsScope;
  kind: 'number' | 'select' | 'boolean' | 'string';
  value: string;
  modified?: boolean;
  unit?: string;
  min?: number;
  max?: number;
  choices?: Array<{ value: string; label: string }>;
};

export type SlicerSettingsPage = {
  id: string;
  label: string;
  groups: Array<{ id: string; label: string; options: string[] }>;
};

export type SlicerObject = { id: string; name: string; hidden: boolean; locked: boolean };

export interface SlicerSettingsSidebarProps {
  printerName?: string;
  printerOptions?: string[];
  onPrinterChange?: (value: string) => void;
  filamentName?: string;
  filamentOptions?: string[];
  onFilamentChange?: (value: string) => void;
  processName?: string;
  processOptions?: string[];
  onProcessChange?: (value: string) => void;
  selectionPanel?: Snippet;
  quick?: boolean;
  onReset?: (key: string) => void;
  pages: SlicerSettingsPage[];
  settings: SlicerSetting[];
  mode: SettingsMode;
  onModeChange: (mode: SettingsMode) => void;
  pageId: string;
  onPageChange: (id: string) => void;
  scope: SettingsScope;
  onScopeChange: (scope: SettingsScope) => void;
  onSettingChange: (key: string, value: string) => void;
  onSettingEditEnd?: () => void;
  supportsObjectState?: boolean;
  objects?: SlicerObject[];
  selectedObjectId?: string;
  onObjectSelect?: (id: string) => void;
  onObjectVisibilityChange?: (id: string, hidden: boolean) => void;
  onObjectLockChange?: (id: string, locked: boolean) => void;
  children?: Snippet;
}

export const modes: SettingsMode[] = ['simple', 'advanced', 'expert'];
/** Schema enum values such as "aligned_back" read as "Aligned back". */
export function humanizeEnumLabel(value: string): string {
  const words = value.replace(/_/g, ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}
