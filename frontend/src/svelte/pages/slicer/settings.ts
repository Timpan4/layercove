import { type SliceJobState, type SliceRequest, type SlicerSchemaOption } from '../../../api/client';
import type { SettingValue } from './workbench.svelte';
import type { WorkbenchSource } from '../../../features/slicer-workbench/source';
import { type SettingsMode, type SlicerSetting } from './sidebar';

export function optionMode(option: SlicerSchemaOption): SettingsMode {
  if (typeof option.mode === 'string') {
    const mode = option.mode.toLowerCase();
    if (mode === 'simple' || mode === 'advanced' || mode === 'expert') return mode;
  }
  if (typeof option.mode === 'number') {
    if (option.mode <= 0) return 'simple';
    if (option.mode === 1) return 'advanced';
    return 'expert';
  }
  return 'simple';
}

export function optionKind(option: SlicerSchemaOption): SlicerSetting['kind'] {
  if (option.choices?.length || option.type === 'enum') return 'select';
  if (option.type === 'bool' || option.type === 'boolean') return 'boolean';
  if (['int', 'integer', 'float', 'number', 'percent'].includes(option.type)) return 'number';
  return 'string';
}

export function parseSettingValue(option: SlicerSchemaOption, value: string): SettingValue {
  const kind = optionKind(option);
  if (kind === 'boolean') return value === 'true';
  if (kind === 'number') return Number(value);
  return value;
}

export interface HistoricalResliceModel {
  jobId: number | null;
  jobState: SliceJobState | undefined;
  enqueue: (request: SliceRequest, sourceOverride?: WorkbenchSource) => Promise<void>;
}
