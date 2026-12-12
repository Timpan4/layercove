import {
  type CalibrationStep,
  type FlowPattern,
  type InventorySpool,
  type SlicerCatalogProfile,
} from '../../../api/client';

export const calibrationTests = [
  {
    id: 'temperature',
    name: 'Temperature',
    model: 'Temperature tower',
    purpose: 'Find the right temperature for this filament.',
    look: 'Compare bridges, overhangs, and stringing. Check layer bonding by hand before choosing a section.',
    options: ['200', '205', '210', '215', '220'],
    unit: '°C',
    field: 'nozzle_temperature',
  },
  {
    name: 'Flow rate',
    id: 'flow_rate',
    model: 'Flow comparison tiles',
    purpose: 'Dial in a smooth, fully filled top surface.',
    look: 'Choose the smoothest tile without gaps or raised ridges. Use the modifier printed on that tile.',
    options: ['-0.04', '-0.02', '0', '+0.02', '+0.04'],
    unit: 'ratio',
    field: 'filament_flow_ratio',
  },
  {
    name: 'Pressure advance',
    id: 'pressure_advance',
    model: 'Pressure advance pattern',
    purpose: 'Keep lines even through corners and speed changes.',
    look: 'Look for even line width and clean corners, without bulges or gaps. The saved PA or K setting depends on your printer.',
    options: ['0.016', '0.020', '0.022', '0.024', '0.028'],
    unit: 'PA / K',
    field: 'pressure_advance',
  },
  {
    name: 'Retraction',
    id: 'retraction',
    model: 'Retraction tower',
    purpose: 'Reduce the strings between separate parts.',
    look: 'Compare stringing between the towers. Check that extrusion resumes cleanly after each travel move.',
    options: ['0.2', '0.4', '0.6', '0.8', '1.0'],
    unit: 'mm',
    field: 'filament_retraction_length',
  },
  {
    name: 'Volumetric flow',
    id: 'volumetric_flow',
    model: 'Maximum flow test',
    purpose: 'Find a flow limit your hotend can sustain.',
    look: 'Find where sustained under-extrusion or surface changes begin. Derive a conservative limit from the real measurement.',
    options: ['12', '15', '18', '21', '24'],
    unit: 'mm³/s',
    field: 'filament_max_volumetric_speed',
  },
] as const;

export const ids: CalibrationStep[] = calibrationTests.map((step) => step.id);

export const fields = [
  { key: 'lowest', label: 'Lowest test value' },
  { key: 'highest', label: 'Highest test value' },
  { key: 'increment', label: 'Step size' },
  { key: 'baseline', label: 'Baseline value' },
] as const;

export type Values = Record<(typeof fields)[number]['key'], string>;

export const empty: Values = { lowest: '', highest: '', increment: '', baseline: '' };

export const generatingStates = ['pending', 'running', 'cancel-requested'];

export const flowPatterns: Record<FlowPattern, { name: string; labels: number[]; additive: boolean }> = {
  yolo: {
    name: 'Orca YOLO (recommended)',
    labels: Array.from({ length: 11 }, (_, i) => (i - 5) / 100),
    additive: true,
  },
  yolo_perfectionist: {
    name: 'Orca YOLO perfectionist',
    labels: Array.from({ length: 16 }, (_, i) => (i - 8) / 200),
    additive: true,
  },
  pass1: { name: 'Pass 1', labels: Array.from({ length: 9 }, (_, i) => (i - 4) * 5), additive: false },
  pass2: { name: 'Pass 2', labels: Array.from({ length: 10 }, (_, i) => i - 9), additive: false },
};

export function isFlowPattern(value: string): value is FlowPattern {
  return Object.hasOwn(flowPatterns, value);
}
// The flow ratio a labelled tile prints with, as Orca's Plater::calib_flowrate sets it.
export function flowRatio(pattern: FlowPattern, baseline: number, modifier: number) {
  const ratio = flowPatterns[pattern].additive ? baseline + modifier : baseline * (1 + modifier / 100);
  return Number(ratio.toPrecision(15));
}
// The name for the saved profile is chosen before the session starts, but sessions have no field
// for it, so this browser keeps it until the session is saved.
const nameKey = (sessionId: number) => `layercove.calibration.profileName.${sessionId}`;

export function rememberName(sessionId: number, name: string) {
  try {
    localStorage.setItem(nameKey(sessionId), name);
  } catch {
    /* Storage can be unavailable; the name can be typed again. */
  }
}

export function recalledName(sessionId: number) {
  try {
    return localStorage.getItem(nameKey(sessionId));
  } catch {
    return null;
  }
}

export function forgetName(sessionId: number) {
  try {
    localStorage.removeItem(nameKey(sessionId));
  } catch {
    /* Storage can be unavailable. */
  }
}

export const spoolLabel = (spool: InventorySpool) =>
  [spool.brand, spool.material, spool.subtype, spool.color_name].filter(Boolean).join(' ');

export function byCompatibility(
  profiles: SlicerCatalogProfile[],
  compatibleIds: Set<number> | null,
  kind: string,
) {
  const groups =
    compatibleIds === null
      ? [{ label: `All ${kind} profiles`, profiles }]
      : [
          {
            label: 'Compatible with this printer profile',
            profiles: profiles.filter((profile) => compatibleIds.has(profile.profile_id)),
          },
          {
            label: `Other ${kind} profiles`,
            profiles: profiles.filter((profile) => !compatibleIds.has(profile.profile_id)),
          },
        ];
  return groups.filter((group) => group.profiles.length > 0);
}
